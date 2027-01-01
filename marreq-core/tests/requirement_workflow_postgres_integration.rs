// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Marreq

//! The requirement workflow tables against PostgreSQL: a save creates,
//! renames (tag swaps included) and removes statuses in one transaction, a
//! status still used by a version cannot be removed, and an update can give
//! the new version its approval atomically. Set `MARREQ_TEST_DATABASE_URL` to
//! a migrated, disposable database; the test truncates application data.

#![cfg(not(feature = "test-helpers"))]

use diesel::connection::SimpleConnection;
use diesel::pg::PgConnection;
use diesel::prelude::*;
use marreq_core::models::NewRequirement;
use marreq_core::repository::{
    ApprovalPolicy, ApprovalPolicyRepository, DieselRepo, LookupRepository, ProjectsRepository,
    RequirementUpdateGuard, RequirementWorkflowRepository, RequirementWorkflowSave,
    RequirementsRepository, VersionApproval, WorkflowStatusUpsert, WorkflowTransitionInsert,
    errors::RepoError,
};

fn state(key: &str, status_id: Option<i32>, title: &str, tag: &str) -> WorkflowStatusUpsert {
    WorkflowStatusUpsert {
        key: key.into(),
        status_id,
        title: title.into(),
        tag: tag.into(),
        description: String::new(),
        tag_color: None,
        approval_level: Some("draft".into()),
        is_initial: false,
        is_final: false,
        requires_closed_out: false,
        position: 0,
        canvas_x: Some(10.0),
        canvas_y: None,
    }
}

fn transition(from: &str, to: &str, kind: &str, label: &str) -> WorkflowTransitionInsert {
    WorkflowTransitionInsert {
        from_key: from.into(),
        to_key: to.into(),
        kind: kind.into(),
        label: label.into(),
        reviewers_only: false,
        requires_reason: false,
        position: 0,
    }
}

#[test]
fn requirement_workflow_saves_atomically() {
    let Ok(database_url) = std::env::var("MARREQ_TEST_DATABASE_URL") else {
        eprintln!(
            "skipping PostgreSQL requirement workflow test: set MARREQ_TEST_DATABASE_URL to a disposable migrated database to run it"
        );
        return;
    };
    // SAFETY: this is the only test in its binary and it runs before any
    // database pool or other thread that reads the environment exists.
    unsafe {
        std::env::set_var("DATABASE_URL", &database_url);
    }

    let mut conn = PgConnection::establish(&database_url).expect("test PostgreSQL connection");
    conn.batch_execute(
        "TRUNCATE users, projects RESTART IDENTITY CASCADE;
         INSERT INTO users (id,username,name,email,password_hash,is_admin) VALUES (1,'rita','Rita','rita@example.test','!',false);
         INSERT INTO projects (id,name,description,status,owner_id,slug) VALUES (1,'P','','active',1,'p'), (2,'Q','','active',1,'q');
         INSERT INTO requirement_status (id,title,description,tag,project_id,is_system) VALUES
           (1,'Draft','','Drf',1,true), (2,'Proposal','','Pro',1,true), (3,'Spare','','Spa',1,false), (4,'Other','','Oth',2,false);
         SELECT setval(pg_get_serial_sequence('requirement_status','id'), 10);
         INSERT INTO categories (id,title,description,tag,project_id) VALUES (1,'General','','G',1);
         INSERT INTO applicability (id,title,description,tag,project_id) VALUES (1,'All','','A',1);
         INSERT INTO requirements (id,project_id,stable_code) VALUES (1,1,'REQ-1');
         INSERT INTO requirement_versions (id,requirement_id,title,description,status_id,author_id,reviewer_id,category_id,applicability_id,created_at,approval_state)
           VALUES (10,1,'Power','The system shall.',2,1,1,1,1,now(),'draft');
         UPDATE requirements SET current_version_id = 10 WHERE id = 1;",
    )
    .expect("seed");

    marreq_core::repository::diesel_repo::init_connection_pool().expect("pool");
    let mut repo = DieselRepo::new().expect("repo");

    let empty = repo.get_requirement_workflow(1).expect("empty workflow");
    assert!(!empty.enabled && empty.states.is_empty() && empty.transitions.is_empty());

    // Swap two tags, add a status and remove an unused one, in one save.
    let mut draft = state("1", Some(1), "Draft", "Pro");
    draft.is_initial = true;
    let review = state("2", Some(2), "In review", "Drf");
    let mut approved = state("new:approved", None, "Approved", "App");
    approved.approval_level = Some("approved".into());
    let save = RequirementWorkflowSave {
        enabled: true,
        states: vec![draft, review, approved],
        transitions: vec![
            transition("1", "2", "move", "Submit"),
            transition("2", "new:approved", "move", "Approve"),
            transition("new:approved", "2", "edit", ""),
        ],
        remove_status_ids: vec![3],
    };
    let saved = repo
        .save_requirement_workflow(1, &save, Some(1))
        .expect("save workflow");
    assert!(saved.enabled);
    assert_eq!(saved.updated_by, Some(1));
    assert_eq!(saved.states.len(), 3);
    assert_eq!(saved.transitions.len(), 3);
    let statuses = repo.get_requirement_status_by_project(1).expect("statuses");
    let tag_of = |id: i32| statuses.iter().find(|s| s.id == id).map(|s| s.tag.clone());
    assert_eq!(tag_of(1).as_deref(), Some("Pro"));
    assert_eq!(tag_of(2).as_deref(), Some("Drf"));
    assert_eq!(tag_of(3), None, "the unused status is removed");
    let new_id = statuses
        .iter()
        .find(|s| s.title == "Approved")
        .expect("created status")
        .id;
    assert!(!statuses.iter().find(|s| s.id == new_id).unwrap().is_system);
    let counts = repo.count_requirements_by_status(1).expect("counts");
    assert_eq!(counts.get(&2), Some(&1));

    // A status in use cannot be removed; the save leaves everything as it was.
    let refused = RequirementWorkflowSave {
        enabled: false,
        states: vec![],
        transitions: vec![],
        remove_status_ids: vec![2],
    };
    assert!(matches!(
        repo.save_requirement_workflow(1, &refused, Some(1)),
        Err(RepoError::BadInput(_))
    ));
    let unchanged = repo.get_requirement_workflow(1).expect("reload");
    assert!(unchanged.enabled);
    assert_eq!(unchanged.transitions.len(), 3);

    // Another project's status is refused.
    let foreign = RequirementWorkflowSave {
        enabled: false,
        states: vec![state("4", Some(4), "Other", "Oth")],
        transitions: vec![],
        remove_status_ids: vec![],
    };
    assert!(repo.save_requirement_workflow(1, &foreign, None).is_err());

    // The database rejects a second initial state.
    let mut first = state("1", Some(1), "Draft", "Pro");
    first.is_initial = true;
    let mut second = state("2", Some(2), "In review", "Drf");
    second.is_initial = true;
    let two_initial = RequirementWorkflowSave {
        enabled: false,
        states: vec![first, second],
        transitions: vec![],
        remove_status_ids: vec![],
    };
    assert!(
        repo.save_requirement_workflow(1, &two_initial, None)
            .is_err()
    );

    // An update can set the new version's approval in the same transaction.
    let moved = repo
        .update_requirement_atomic(
            1,
            &NewRequirement {
                id: Some(1),
                title: "Power".into(),
                description: "The system shall.".into(),
                author_id: 1,
                category_id: 1,
                status_id: new_id,
                reference_code: "REQ-1".into(),
                reviewer_id: 1,
                applicability_id: 1,
                justification: None,
                project_id: 1,
            },
            &[],
            None,
            None,
            "Requirement moved",
            1,
            Some(&RequirementUpdateGuard {
                version_id: Some(10),
                approval_state: Some("draft".into()),
                new_version_approval: Some(VersionApproval {
                    state: "approved".into(),
                    approved_by: Some(1),
                    approved_at: Some(chrono::Utc::now().naive_utc()),
                    ..Default::default()
                }),
            }),
        )
        .expect("move");
    assert_eq!(moved.status_id, new_id);
    assert_eq!(moved.approval_state, "approved");
    let version = repo
        .get_requirement_version_by_id(moved.current_version_id.unwrap())
        .expect("new version");
    assert_eq!(version.approved_by, Some(1));

    // Who counts as author: the author field and whoever wrote the text. A
    // version that only changes the status keeps the writer of the previous one.
    conn.batch_execute(
        "INSERT INTO users (id,username,name,email,password_hash,is_admin) VALUES
           (2,'ben','Ben','ben@example.test','!',false), (3,'cam','Cam','cam@example.test','!',false);
         SELECT setval(pg_get_serial_sequence('requirements','id'), 10);",
    )
    .expect("more users");
    assert_eq!(repo.get_requirement_version_authors(10).unwrap(), [1]);
    let payload = |id: Option<i32>, code: &str, title: &str, status_id: i32| NewRequirement {
        id,
        title: title.into(),
        description: "The system shall.".into(),
        author_id: 1,
        category_id: 1,
        status_id,
        reference_code: code.into(),
        reviewer_id: 1,
        applicability_id: 1,
        justification: None,
        project_id: 1,
    };
    for (title, status_id, actor, writer) in [
        ("New text", 1, 2, 2),
        ("New text", 2, 3, 2),
        ("Newer text", 2, 3, 3),
    ] {
        let saved = repo
            .update_requirement_atomic(
                1,
                &payload(Some(1), "REQ-1", title, status_id),
                &[],
                None,
                None,
                "Requirement updated",
                actor,
                None,
            )
            .expect("update");
        let authors = repo
            .get_requirement_version_authors(saved.current_version_id.unwrap())
            .unwrap();
        assert_eq!(authors, [1, writer], "{title} by {actor}");
    }
    let created = repo
        .create_requirement_atomic(&payload(None, "REQ-2", "Mass", 1), &[], None, &[], 2, None)
        .expect("create");
    let version = repo
        .get_requirement_by_id(created)
        .unwrap()
        .current_version_id
        .unwrap();
    assert_eq!(
        repo.get_requirement_version_authors(version).unwrap(),
        [1, 2]
    );

    // The approval rule: off until saved, per project, and replaceable.
    for author_cannot_approve in [true, false, true] {
        let policy = ApprovalPolicy {
            author_cannot_approve,
        };
        repo.save_approval_policy(1, policy, 1).expect("save rule");
        assert_eq!(repo.get_approval_policy(1).unwrap(), policy);
        assert_eq!(
            repo.get_approval_policy(2).unwrap(),
            ApprovalPolicy::default()
        );
    }

    // Deleting the project (as releases without the workflow also do) removes its workflow.
    repo.delete_project(1).expect("delete project");
    let left: i64 = diesel::dsl::sql::<diesel::sql_types::BigInt>(
        "SELECT (SELECT count(*) FROM requirement_workflows) + (SELECT count(*) FROM requirement_workflow_states) + (SELECT count(*) FROM requirement_workflow_transitions) + (SELECT count(*) FROM project_approval_policies)",
    )
    .get_result(&mut conn)
    .expect("count");
    assert_eq!(left, 0);

    wait_for_quiet_pool(&repo);
}

/// See `requirement_update_postgres_integration.rs`.
fn wait_for_quiet_pool(repo: &DieselRepo) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
    while std::time::Instant::now() < deadline {
        let s = repo.pool_stats();
        if s.available == s.current_size && s.available >= s.min_idle {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
}
