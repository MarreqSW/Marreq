// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Marreq

//! Production-path discussion authorization, audit, exports and concurrency.

use diesel::connection::SimpleConnection;
use diesel::prelude::*;
use diesel::sql_types::{Integer, Text};
use rocket::http::{ContentType, Status};
use rocket::local::asynchronous::Client;
use serde_json::{Value, json};

use super::{RES_BASE, bearer, insert_token, status_of};

pub(super) async fn exercise(client: &Client, conn: &mut PgConnection, uc_id: i64) {
    use marreq_core::auth::guards::AuthenticationSource;
    use marreq_core::repository::discussions::{
        CommentChange, DiscussionActor, DiscussionKind, DiscussionRepository, DiscussionTarget,
    };
    use marreq_core::repository::{
        DieselRepo, NotificationRepository, RequirementCommentsRepository, UseCasesRepository,
        errors::RepoError,
    };

    for (token, user, scopes) in [
        (
            "discussion-author",
            2,
            vec![
                "requirements:write",
                "requirements:read",
                "use_cases:write",
                "use_cases:read",
            ],
        ),
        (
            "discussion-owner",
            1,
            vec![
                "requirements:write",
                "requirements:read",
                "use_cases:write",
                "use_cases:read",
            ],
        ),
        (
            "discussion-viewer",
            4,
            vec![
                "requirements:write",
                "requirements:read",
                "use_cases:write",
                "use_cases:read",
            ],
        ),
    ] {
        if user == 4 {
            conn.batch_execute(
                "INSERT INTO users (id,username,name,email,password_hash,is_admin) VALUES
                (4,'viewer','Viewer','viewer@example.test','!',false);
                INSERT INTO project_members (project_id,user_id,role) VALUES (1,4,4)",
            )
            .unwrap();
        }
        insert_token(conn, token, user, &scopes, false, false);
    }

    async fn assert_exports(client: &Client, expected: bool) {
        use calamine::Reader;
        let xlsx = client
            .get(format!("{RES_BASE}/exports/requirements.xlsx"))
            .header(bearer("catalog-project-a"))
            .dispatch()
            .await;
        assert_eq!(xlsx.status(), Status::Ok);
        let mut workbook: calamine::Xlsx<_> =
            calamine::open_workbook_from_rs(std::io::Cursor::new(xlsx.into_bytes().await.unwrap()))
                .unwrap();
        let comments = workbook.worksheet_range("Comments").unwrap();
        assert_eq!(
            comments
                .cells()
                .any(|(_, _, cell)| cell.to_string().contains("Corrected @manager @viewer")),
            expected
        );
        let reqif = client
            .get(format!("{RES_BASE}/exports/requirements.reqif"))
            .header(bearer("catalog-project-a"))
            .dispatch()
            .await;
        assert_eq!(reqif.status(), Status::Ok);
        assert_eq!(
            reqif
                .into_string()
                .await
                .unwrap()
                .contains("Corrected @manager @viewer"),
            expected
        );
    }

    let actor = |user_id| DiscussionActor {
        user_id,
        source: AuthenticationSource::Session,
        ip_address: None,
        user_agent: None,
    };
    let mut repo = DieselRepo::new().unwrap();
    let mut first_requirement_target = None;
    for (index, (list, parent_id, kind, payload)) in [
        (
            format!("{RES_BASE}/requirements/1/comments"),
            1,
            DiscussionKind::Requirement,
            json!({"body":"Secret review text @manager", "requirement_version_id":1}),
        ),
        (
            format!("{RES_BASE}/use-cases/{uc_id}/comments"),
            uc_id as i32,
            DiscussionKind::UseCase,
            json!({"body":"Secret review text @manager", "element_id":"s_test1"}),
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let run =
            |method, path, token, body, key| status_of(client, method, path, token, body, key);
        let create = || payload.clone();
        let patch = |expected_revision| json!({"body":"Corrected @manager @viewer", "expected_revision": expected_revision});
        let key = Some("discussion-create");
        let (status, response) = run("POST", &list, "discussion-author", Some(create()), key).await;
        assert_eq!(status, Status::Created, "{response}");
        let created: Value = serde_json::from_str(&response).unwrap();
        assert_eq!(created["revision"], 1);
        assert_eq!(created["can_edit"], true);
        let comment_id = created["id"].as_i64().unwrap() as i32;
        let item = format!("{list}/{comment_id}");
        let history = format!("{item}/history");
        let target = DiscussionTarget {
            kind,
            project_id: 1,
            parent_id,
            comment_id,
        };

        assert_eq!(
            client
                .patch(&item)
                .header(ContentType::JSON)
                .body(patch(1).to_string())
                .dispatch()
                .await
                .status(),
            Status::Unauthorized
        );
        for other in ["discussion-owner", "discussion-viewer"] {
            assert_eq!(
                run("PATCH", &item, other, Some(patch(1)), None).await.0,
                Status::Forbidden
            );
        }
        let delete_first_revision = format!("{item}?expected_revision=1");
        assert_eq!(
            run(
                "DELETE",
                &delete_first_revision,
                "discussion-viewer",
                None,
                None
            )
            .await
            .0,
            Status::Forbidden
        );
        let wrong_parent = item.replace(&format!("/{parent_id}/comments"), "/9999/comments");
        assert_eq!(
            run(
                "PATCH",
                &wrong_parent,
                "discussion-author",
                Some(patch(1)),
                None
            )
            .await
            .0,
            Status::NotFound
        );
        assert_eq!(
            run("GET", &history, "discussion-author", None, None)
                .await
                .0,
            Status::Forbidden
        );
        assert_eq!(
            run(
                "PATCH",
                &item,
                if index == 0 { "req-read" } else { "uc-read" },
                Some(patch(1)),
                None
            )
            .await
            .0,
            Status::Forbidden
        );
        assert_eq!(
            run(
                "PATCH",
                &item,
                "discussion-author",
                Some(json!({"expected_revision":1,"body":"  Secret review text @manager  "})),
                None
            )
            .await
            .0,
            Status::Ok
        );

        conn.batch_execute("ALTER TABLE logs ADD CONSTRAINT discussion_test_audit_failure CHECK (action_type <> 'UPDATE') NOT VALID").unwrap();
        let failure = repo.mutate_comment(
            &actor(2),
            target,
            1,
            CommentChange::Edit("rejected @viewer"),
        );
        assert!(matches!(failure, Err(RepoError::Db(_))));
        conn.batch_execute("ALTER TABLE logs DROP CONSTRAINT discussion_test_audit_failure")
            .unwrap();
        conn.batch_execute("ALTER TABLE discussion_comment_revisions ADD CONSTRAINT discussion_test_history_failure CHECK (revision <> 1) NOT VALID").unwrap();
        let failure = repo.mutate_comment(
            &actor(2),
            target,
            1,
            CommentChange::Edit("rejected @viewer"),
        );
        assert!(matches!(failure, Err(RepoError::Db(_))));
        conn.batch_execute("ALTER TABLE discussion_comment_revisions DROP CONSTRAINT discussion_test_history_failure").unwrap();
        assert_eq!(repo.comment_history(&actor(1), target).unwrap().len(), 1);
        assert_eq!(
            repo.get_notifications_for_user(4, 10, false).unwrap().len(),
            index
        );

        let (status, response) =
            run("PATCH", &item, "discussion-author", Some(patch(1)), None).await;
        assert_eq!(status, Status::Ok, "{response}");
        let edited: Value = serde_json::from_str(&response).unwrap();
        assert_eq!(edited["revision"], 2);
        assert!(edited["updated_at"].is_string());
        assert_eq!(
            run("PATCH", &item, "discussion-author", Some(patch(1)), None)
                .await
                .0,
            Status::Conflict
        );
        let (status, response) = run("POST", &list, "discussion-author", Some(create()), key).await;
        assert_eq!(status, Status::Created, "{response}");
        let replayed: Value = serde_json::from_str(&response).unwrap();
        for field in [
            "id",
            "author_id",
            "created_at",
            "element_id",
            "requirement_version_id",
        ] {
            assert_eq!(replayed[field], created[field]);
        }
        assert_eq!(replayed["body"], "Corrected @manager @viewer");
        assert_eq!(
            repo.get_notifications_for_user(4, 10, false).unwrap().len(),
            index + 1
        );
        let manager_notices = repo.get_notifications_for_user(1, 10, false).unwrap();
        assert_eq!(
            manager_notices
                .iter()
                .filter(|n| n.notification_type == "mentioned")
                .count(),
            index + 1
        );
        assert!(
            manager_notices
                .iter()
                .filter(|n| n.notification_type == "mentioned")
                .all(|n| n.body.is_none())
        );

        if index == 0 {
            assert_exports(client, true).await;
        }
        // Simulate older installations retaining the entire creation response.
        diesel::sql_query("UPDATE mcp_idempotency SET response_json = jsonb_build_object('id', $1::integer, 'body', 'Legacy body') WHERE idempotency_key = 'discussion-create' AND target_key = $2")
            .bind::<Integer, _>(comment_id)
            .bind::<Text, _>(match kind {
                DiscussionKind::Requirement => format!("project:1:requirement:{parent_id}"),
                DiscussionKind::UseCase => format!("project:1:use_case:{parent_id}:comments"),
            })
            .execute(conn).unwrap();
        let other_project_item = item.replacen(RES_BASE, "/api/projects/2", 1);
        assert_eq!(
            run(
                "PATCH",
                &other_project_item,
                "catalog-project-a",
                Some(patch(2)),
                None
            )
            .await
            .0,
            Status::Forbidden
        );
        conn.batch_execute("DELETE FROM project_members WHERE project_id = 1 AND user_id = 2")
            .unwrap();
        assert_eq!(
            run("POST", &list, "discussion-author", Some(create()), key)
                .await
                .0,
            Status::Forbidden
        );
        conn.batch_execute("INSERT INTO project_members (project_id,user_id,role) VALUES (1,2,3)")
            .unwrap();
        let delete = format!("{item}?expected_revision=2");
        assert_eq!(
            run("DELETE", &delete, "discussion-owner", None, None)
                .await
                .0,
            Status::NoContent
        );
        assert_eq!(
            run("DELETE", &delete, "discussion-owner", None, None)
                .await
                .0,
            Status::Conflict
        );
        assert_eq!(
            run("PATCH", &item, "discussion-author", Some(patch(3)), None)
                .await
                .0,
            Status::Conflict
        );
        assert_eq!(
            run("POST", &list, "discussion-author", Some(create()), key)
                .await
                .0,
            Status::NotFound
        );
        // A missing stored response exercises reconstruction from the comment identity.
        conn.batch_execute("UPDATE mcp_idempotency SET response_json = NULL WHERE idempotency_key = 'discussion-create'").unwrap();
        assert_eq!(
            run("POST", &list, "discussion-author", Some(create()), key)
                .await
                .0,
            Status::NotFound
        );
        if index == 0 {
            assert_exports(client, false).await;
        }
        let (status, response) = run("GET", &list, "discussion-viewer", None, None).await;
        assert_eq!(status, Status::Ok);
        assert_eq!(response, "[]");
        let (status, response) = run("GET", &history, "discussion-owner", None, None).await;
        assert_eq!(status, Status::Ok, "{response}");
        let revisions: Value = serde_json::from_str(&response).unwrap();
        assert_eq!(revisions[0]["body"], created["body"]);
        assert_eq!(revisions[1]["body"], edited["body"]);
        assert_eq!(revisions[1]["actor_id"], 2);
        assert_eq!(revisions[2]["operation"], "deleted");
        assert_eq!(revisions[2]["actor_id"], 1);
        assert!(revisions[2]["body"].is_null());
        if index == 0 {
            first_requirement_target = Some(target);
        } else {
            assert!(repo.list_use_case_versions(parent_id).unwrap().is_empty());
        }
    }

    conn.batch_execute("DELETE FROM project_members WHERE project_id = 1 AND user_id = 4")
        .unwrap();
    assert!(
        repo.get_notifications_for_user(4, 10, false)
            .unwrap()
            .is_empty()
    );
    assert_eq!(repo.count_unread_notifications(4).unwrap(), 0);

    let target = first_requirement_target.unwrap();
    let current = repo
        .list_comments_by_requirement(target.parent_id, None)
        .unwrap();
    assert!(current.is_empty());

    conn.batch_execute("INSERT INTO requirement_comments (id,requirement_id,requirement_version_id,author_id,body) VALUES
        (101,1,1,2,'A'), (102,1,1,2,'B'), (103,1,1,2,'C'), (104,1,1,2,'D')").unwrap();
    for (comment_id, left, right) in [
        (
            101,
            CommentChange::Edit("Left"),
            CommentChange::Edit("Right"),
        ),
        (102, CommentChange::Edit("Left"), CommentChange::Delete),
        (103, CommentChange::Delete, CommentChange::Delete),
    ] {
        let target = DiscussionTarget {
            comment_id,
            ..target
        };
        let barrier = std::sync::Barrier::new(2);
        std::thread::scope(|scope| {
            let run = |change| {
                let mut repo = DieselRepo::new().unwrap();
                barrier.wait();
                repo.mutate_comment(&actor(2), target, 1, change)
            };
            let first = scope.spawn(move || run(left));
            let second = run(right);
            let results = [first.join().unwrap(), second];
            assert_eq!(results.iter().filter(|r| r.is_ok()).count(), 1);
            assert_eq!(
                results
                    .iter()
                    .filter(|r| matches!(r, Err(RepoError::Conflict(_))))
                    .count(),
                1
            );
        });
        assert_eq!(repo.comment_history(&actor(1), target).unwrap().len(), 2);
    }

    let target = DiscussionTarget {
        comment_id: 104,
        ..target
    };
    let expect_denied_after_change =
        |conn: &mut PgConnection, change, expected: fn(&RepoError) -> bool| {
            conn.batch_execute("BEGIN").unwrap();
            conn.batch_execute(change).unwrap();
            let result = std::thread::scope(|scope| {
                let writer = scope.spawn(|| {
                    DieselRepo::new().unwrap().mutate_comment(
                        &actor(2),
                        target,
                        1,
                        CommentChange::Edit("Denied"),
                    )
                });
                conn.batch_execute("COMMIT").unwrap();
                writer.join().unwrap()
            });
            assert!(result.as_ref().is_err_and(expected), "{result:?}");
        };
    expect_denied_after_change(
        conn,
        "UPDATE requirement_versions SET approval_state = 'approved' WHERE id = 1",
        |e| matches!(e, RepoError::Unauthorized),
    );
    conn.batch_execute("UPDATE requirement_versions SET approval_state = 'draft' WHERE id = 1")
        .unwrap();
    expect_denied_after_change(
        conn,
        "UPDATE projects SET archived_at = now(), archived_by = 1 WHERE id = 1",
        |e| matches!(e, RepoError::Archived),
    );
    conn.batch_execute("UPDATE projects SET archived_at = NULL, archived_by = NULL WHERE id = 1")
        .unwrap();
    expect_denied_after_change(
        conn,
        "DELETE FROM project_members WHERE project_id = 1 AND user_id = 2",
        |e| matches!(e, RepoError::Unauthorized),
    );
    conn.batch_execute("INSERT INTO project_members (project_id,user_id,role) VALUES (1,2,3)")
        .unwrap();
    assert_eq!(repo.comment_history(&actor(1), target).unwrap().len(), 1);
    assert_eq!(
        repo.list_comments_by_requirement(1, Some(1))
            .unwrap()
            .last()
            .unwrap()
            .requirement_version_id,
        Some(1)
    );

    // A published use case version uses its own approval and element association.
    let version = diesel::sql_query(
        "INSERT INTO use_case_versions
        (use_case_id, version_number, document, title, created_by)
        SELECT use_case_id, 1, document, 'Published fixture', 1 FROM use_case_drafts
        WHERE use_case_id = $1 RETURNING id",
    )
    .bind::<Integer, _>(uc_id as i32)
    .get_result::<super::InsertedId>(conn)
    .unwrap()
    .id;
    let list = format!("{RES_BASE}/use-cases/{uc_id}/comments");
    let (status, response) = status_of(
        client,
        "POST",
        &list,
        "discussion-author",
        Some(
            json!({"body":"Versioned step", "use_case_version_id":version, "element_id":"s_test1"}),
        ),
        None,
    )
    .await;
    assert_eq!(status, Status::Created, "{response}");
    let created: Value = serde_json::from_str(&response).unwrap();
    let item = format!("{list}/{}", created["id"]);
    diesel::sql_query("UPDATE use_case_versions SET approval_state = 'approved' WHERE id = $1")
        .bind::<Integer, _>(version)
        .execute(conn)
        .unwrap();
    assert_eq!(
        status_of(
            client,
            "PATCH",
            &item,
            "discussion-author",
            Some(json!({"expected_revision":1,"body":"Locked"})),
            None
        )
        .await
        .0,
        Status::Forbidden
    );
    assert_eq!(
        status_of(
            client,
            "DELETE",
            &format!("{item}?expected_revision=1"),
            "discussion-owner",
            None,
            None
        )
        .await
        .0,
        Status::Forbidden
    );
    let list = format!("{list}?version_id={version}&element_id=s_test1");
    let (status, response) = status_of(client, "GET", &list, "discussion-owner", None, None).await;
    assert_eq!(status, Status::Ok, "{response}");
    let filtered: Value = serde_json::from_str(&response).unwrap();
    assert_eq!(filtered[0]["body"], created["body"]);
    assert_eq!(filtered[0]["use_case_version_id"], version);
    assert_eq!(filtered[0]["element_id"], "s_test1");
    assert_eq!(filtered[0]["can_delete"], false);
    assert_eq!(repo.list_use_case_versions(uc_id as i32).unwrap().len(), 1);
}
