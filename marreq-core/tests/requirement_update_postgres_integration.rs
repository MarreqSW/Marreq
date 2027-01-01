// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Marreq

//! Custom-field values across requirement versions against PostgreSQL
//! (issue #369): an update that does not send custom fields keeps them on the
//! new version; one that sends them replaces them. A new version also makes
//! the use case links to the requirement suspect (issue #400). Set
//! `MARREQ_TEST_DATABASE_URL` to a migrated, disposable database; the test
//! truncates application data.

#![cfg(not(feature = "test-helpers"))]

use diesel::connection::SimpleConnection;
use diesel::pg::PgConnection;
use diesel::prelude::*;
use marreq_core::models::{CustomFieldValueInput, NewRequirement};
use marreq_core::repository::{
    CustomFieldRepository, DieselRepo, RequirementUpdateGuard, RequirementsRepository,
    UseCasesRepository, errors::RepoError,
};

#[test]
fn requirement_update_keeps_or_replaces_custom_field_values() {
    let Ok(database_url) = std::env::var("MARREQ_TEST_DATABASE_URL") else {
        eprintln!(
            "skipping PostgreSQL requirement update test: set MARREQ_TEST_DATABASE_URL to a disposable migrated database to run it"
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
         INSERT INTO users (id,username,name,email,password_hash,is_admin) VALUES (1,'rita','Rita','rita@example.test','!',false), (2,'omar','Omar','omar@example.test','!',false);
         INSERT INTO projects (id,name,description,status,owner_id,slug) VALUES (1,'P','','active',1,'p');
         INSERT INTO requirement_status (id,title,description,tag,project_id) VALUES (1,'Draft','','D',1);
         INSERT INTO categories (id,title,description,tag,project_id) VALUES (1,'General','','G',1);
         INSERT INTO applicability (id,title,description,tag,project_id) VALUES (1,'All','','A',1);
         INSERT INTO custom_field_definitions (id,project_id,label,field_type,sort_order) VALUES (1,1,'Priority','text',0), (2,1,'Owner','text',1);
         INSERT INTO requirements (id,project_id,stable_code) VALUES (1,1,'REQ-1');
         INSERT INTO requirement_versions (id,requirement_id,title,description,status_id,author_id,reviewer_id,category_id,applicability_id,created_at,approval_state)
           VALUES (10,1,'Power','The system shall.',1,1,1,1,1,now(),'draft');
         UPDATE requirements SET current_version_id = 10 WHERE id = 1;
         INSERT INTO custom_field_values (requirement_version_id,custom_field_definition_id,value) VALUES (10,1,'High'), (10,2,NULL);
         INSERT INTO use_cases (id,project_id,reference_code) VALUES (1,1,'UC-001');
         INSERT INTO use_case_links (project_id,use_case_id,element_id,requirement_id,linked_requirement_version_id) VALUES (1,1,'s_A',1,10);",
    )
    .expect("seed");

    marreq_core::repository::diesel_repo::init_connection_pool().expect("pool");
    let mut repo = DieselRepo::new().expect("repo");
    let edit = |justification: &str| NewRequirement {
        id: Some(1),
        title: "Power".into(),
        description: "The system shall.".into(),
        author_id: 1,
        category_id: 1,
        status_id: 1,
        reference_code: "REQ-1".into(),
        reviewer_id: 1,
        applicability_id: 1,
        justification: Some(justification.into()),
        project_id: 1,
    };
    let values_of = |repo: &DieselRepo, version_id: i32| {
        let mut values: Vec<(i32, Option<String>)> = repo
            .get_custom_field_values_for_version(version_id)
            .expect("custom field values")
            .into_iter()
            .map(|v| (v.field_id, v.value))
            .collect();
        values.sort();
        values
    };

    // No custom fields in the update: the new version keeps them, NULLs included.
    let updated = repo
        .update_requirement_atomic(
            1,
            &edit("Budget"),
            &[],
            None,
            None,
            "Requirement updated",
            1,
            None,
        )
        .expect("update without custom fields");
    let v2 = updated.current_version_id.expect("new version");
    assert_ne!(v2, 10);
    let link = &repo.list_use_case_links_for_requirement(1).expect("links")[0];
    assert!(
        link.suspect,
        "the use case link goes suspect with the new version"
    );
    assert_eq!(link.triggering_version_id, Some(v2));
    assert_eq!(
        values_of(&repo, v2),
        vec![(1, Some("High".into())), (2, None)]
    );
    assert_eq!(
        values_of(&repo, 10),
        vec![(1, Some("High".into())), (2, None)],
        "the old version keeps its own values"
    );

    // Custom fields in the update replace them.
    let replaced = [CustomFieldValueInput {
        field_id: 2,
        value: Some("Rita".into()),
    }];
    let updated = repo
        .update_requirement_atomic(
            1,
            &edit("Budget 2"),
            &[],
            Some(&replaced),
            None,
            "Requirement updated",
            1,
            None,
        )
        .expect("update with custom fields");
    let v3 = updated.current_version_id.expect("new version");
    assert_eq!(values_of(&repo, v3), vec![(2, Some("Rita".into()))]);

    // An explicitly empty list clears them.
    let updated = repo
        .update_requirement_atomic(
            1,
            &edit("Budget 3"),
            &[],
            Some(&[]),
            None,
            "Requirement updated",
            1,
            None,
        )
        .expect("update clearing custom fields");
    assert!(values_of(&repo, updated.current_version_id.unwrap()).is_empty());

    let draft_id = updated.current_version_id;
    let draft_guard = RequirementUpdateGuard {
        version_id: draft_id,
        approval_state: Some("draft".into()),
        new_version_approval: None,
    };
    repo.set_requirement_version_approval(draft_id.unwrap(), "reviewed", 1)
        .expect("review current version");
    let edit_with_guard = |repo: &mut DieselRepo, title: &str, guard: &RequirementUpdateGuard| {
        let mut payload = edit("Budget 4");
        payload.title = title.into();
        repo.update_requirement_atomic(
            1,
            &payload,
            &[],
            None,
            None,
            "Requirement updated",
            1,
            Some(guard),
        )
    };
    assert!(matches!(
        edit_with_guard(&mut repo, "Cannot overwrite review", &draft_guard),
        Err(RepoError::Conflict(_))
    ));
    repo.set_requirement_version_approval(draft_id.unwrap(), "approved", 1)
        .expect("approve current version");
    let approved_guard = RequirementUpdateGuard {
        version_id: draft_id,
        approval_state: Some("approved".into()),
        new_version_approval: None,
    };
    let writers = std::sync::Barrier::new(2);
    std::thread::scope(|scope| {
        let submit = |title| {
            let mut repo = DieselRepo::new().expect("concurrent writer");
            writers.wait();
            edit_with_guard(&mut repo, title, &approved_guard)
        };
        let first = scope.spawn(move || submit("First writer"));
        let second = scope.spawn(move || submit("Second writer"));
        let results = [first.join().unwrap(), second.join().unwrap()];
        assert_eq!(results.iter().filter(|result| result.is_ok()).count(), 1);
        assert!(
            results
                .iter()
                .any(|result| matches!(result, Err(RepoError::Conflict(_))))
        );
    });
    let current = repo.get_requirement_by_id(1).expect("current requirement");
    assert_eq!(current.approval_state, "draft");
    let historical = repo
        .get_requirement_version_by_id(draft_id.unwrap())
        .expect("historical version");
    assert_eq!(historical.approval_state, "approved");
    assert_eq!(historical.approved_by, Some(1));
    assert_eq!(historical.title, "Power");

    // Two reviewers at once: the second one waits for the first and does not
    // replace the recorded reviewer.
    let current_id = current.current_version_id.expect("current version");
    let second = conn
        .transaction::<_, diesel::result::Error, _>(|conn| {
            conn.batch_execute(&format!(
                "UPDATE requirement_versions SET approval_state='reviewed', reviewed_by=1, reviewed_at=now() WHERE id={current_id}"
            ))?;
            let second = std::thread::spawn(move || {
                let mut repo = DieselRepo::new().expect("second reviewer");
                repo.set_requirement_version_approval(current_id, "reviewed", 2)
            });
            // Commit once the second reviewer waits for the row.
            let mut watcher = PgConnection::establish(&database_url)
                .expect("watcher connection");
            let waiting = || {
                diesel::select(diesel::dsl::sql::<diesel::sql_types::Bool>(
                    "EXISTS (SELECT 1 FROM pg_locks WHERE NOT granted)",
                ))
                .get_result::<bool>(&mut watcher)
                .expect("locks")
            };
            assert!(
                std::iter::repeat_with(waiting).take(400).any(|waiting| {
                    std::thread::sleep(std::time::Duration::from_millis(25));
                    waiting
                }),
                "the second reviewer never waited"
            );
            Ok(second)
        })
        .expect("first review");
    let second = second.join().unwrap().expect("second review");
    assert_eq!(second.reviewed_by, Some(1));
    let stored = repo.get_requirement_version_by_id(current_id).unwrap();
    assert_eq!(stored.reviewed_by, Some(1));

    wait_for_quiet_pool(&repo);
}

/// r2d2 opens connections in the background to keep `min_idle` after
/// checkouts. Exiting while one is still being established can crash in
/// libpq / OpenSSL teardown (seen in CI as SIGSEGV after the test passed), so
/// wait until every connection the pool counts is established and idle.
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
