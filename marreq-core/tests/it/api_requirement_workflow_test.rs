// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Marreq

#![cfg(feature = "test-helpers")]

//! Configurable requirement workflow: configuration API, moves, edit outcomes
//! and the legacy approval endpoint under an enabled workflow.

use marreq_core::models::*;
use marreq_core::status_enums::ProjectStatus;
use rocket::http::{ContentType, Cookie, Status};
use rocket::local::asynchronous::Client;
use serde_json::{Value, json};

mod test_support {
    use super::*;
    use marreq_core::app::AppState;
    use marreq_core::auth::session::test_session_cookie_for;
    use marreq_core::repository::{CacheRepository, diesel_repo_mock::DieselRepoMock};
    use std::sync::{Arc, RwLock};

    pub type TestAppState = AppState<CacheRepository<DieselRepoMock>>;

    pub const ADMIN: i32 = 1;
    pub const AUTHOR: i32 = 2;

    pub async fn test_client() -> Client {
        marreq_core::deployment::install_test_server_mode();
        let state: TestAppState = AppState {
            repo: Arc::new(RwLock::new(CacheRepository::new(base_repo(), 0))),
        };
        let rocket = rocket::build()
            .manage(state)
            .manage(marreq_core::auth::AuthConfig::default())
            .manage(marreq_core::auth::rate_limiter::LoginRateLimiter::new())
            .mount("/api", marreq_core::api::routes());
        crate::contract::tracked(rocket)
            .await
            .expect("rocket instance")
    }

    fn status(id: i32, title: &str, tag: &str) -> RequirementStatus {
        RequirementStatus {
            id,
            title: title.into(),
            description: String::new(),
            tag: tag.into(),
            project_id: 1,
            is_system: true,
            tag_color: None,
        }
    }

    fn base_repo() -> DieselRepoMock {
        let mut repo = DieselRepoMock::default();
        let mut admin = DieselRepoMock::make_user(ADMIN, "admin", "hash");
        admin.is_admin = true;
        repo.users.insert(ADMIN, admin);
        repo.users
            .insert(AUTHOR, DieselRepoMock::make_user(AUTHOR, "author", "hash"));
        repo.projects.insert(
            1,
            Project {
                id: 1,
                name: "Workflow".into(),
                description: None,
                creation_date: None,
                update_date: None,
                status: ProjectStatus::Active,
                owner_id: Some(ADMIN),
                slug: "workflow".into(),
                group_id: None,
                archived_at: None,
                archived_by: None,
            },
        );
        for (user_id, role) in [(ADMIN, 1), (AUTHOR, 3)] {
            repo.project_members.push(ProjectMember {
                project_id: 1,
                user_id,
                role,
                created_at: chrono::Utc::now().naive_utc(),
                updated_at: chrono::Utc::now().naive_utc(),
            });
        }
        // The statuses every project had before the workflow existed.
        for (id, title, tag) in [
            (1, "Draft", "Drf"),
            (2, "Proposal", "Pro"),
            (3, "Accepted", "Acc"),
            (4, "Rejected", "Rej"),
            (5, "Cancelled", "Can"),
            (6, "Finished", "Fsh"),
        ] {
            repo.requirement_statuses.insert(id, status(id, title, tag));
        }
        repo.categories.insert(
            1,
            Category {
                id: 1,
                title: "Systems".into(),
                description: String::new(),
                tag: "SYS".into(),
                project_id: 1,
            },
        );
        repo.verification_methods.insert(
            1,
            VerificationMethod {
                id: 1,
                title: "Test".into(),
                description: String::new(),
                tag: "TEST".into(),
                project_id: 1,
            },
        );
        repo.applicability.insert(
            1,
            Applicability {
                id: 1,
                title: "All".into(),
                description: String::new(),
                tag: "ALL".into(),
                project_id: 1,
            },
        );
        repo
    }

    pub fn session(client: &Client, user_id: i32) -> Cookie<'static> {
        let state = client
            .rocket()
            .state::<TestAppState>()
            .expect("managed app state");
        test_session_cookie_for(state, user_id)
    }
}

use test_support::*;

async fn get_json(client: &Client, user: i32, path: &str) -> (Status, Value) {
    let response = client
        .get(path.to_string())
        .private_cookie(session(client, user))
        .dispatch()
        .await;
    let status = response.status();
    (status, response.into_json().await.unwrap_or(Value::Null))
}

async fn send_json(
    client: &Client,
    user: i32,
    method: rocket::http::Method,
    path: &str,
    body: Value,
) -> (Status, Value) {
    let response = client
        .req(method, path.to_string())
        .header(ContentType::JSON)
        .private_cookie(session(client, user))
        .body(body.to_string())
        .dispatch()
        .await;
    let status = response.status();
    (status, response.into_json().await.unwrap_or(Value::Null))
}

use rocket::http::Method::{Patch, Post, Put};

/// Adopt the default template and return the saved workflow.
async fn enable_default_workflow(client: &Client) -> Value {
    let (status, template) = get_json(
        client,
        ADMIN,
        "/api/projects/1/requirement-workflow/template",
    )
    .await;
    assert_eq!(status, Status::Ok, "{template}");
    let mut document = template.clone();
    document["enabled"] = json!(true);
    let (status, saved) = send_json(
        client,
        ADMIN,
        Put,
        "/api/projects/1/requirement-workflow",
        document,
    )
    .await;
    assert_eq!(status, Status::Ok, "{saved}");
    assert_eq!(saved["enabled"], json!(true));
    saved
}

fn state_id(workflow: &Value, title: &str) -> i64 {
    workflow["states"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["title"] == title)
        .unwrap_or_else(|| panic!("no state {title} in {workflow}"))["status_id"]
        .as_i64()
        .unwrap()
}

async fn create_requirement(client: &Client, user: i32, status_id: i64) -> (Status, Value) {
    static NEXT: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(1);
    let code = format!(
        "WF-{:03}",
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    );
    send_json(
        client,
        user,
        Post,
        "/api/projects/1/requirements",
        json!({
            "title": "Telemetry downlink",
            "description": "The satellite shall downlink telemetry.",
            "verification_method_ids": [1],
            "status_id": status_id,
            "reference_code": code,
            "category_id": 1,
            "applicability_id": 1,
            "author_id": user,
            "reviewer_id": ADMIN,
            "project_id": 1
        }),
    )
    .await
}

async fn requirement(client: &Client, id: i64) -> Value {
    let (status, body) =
        get_json(client, ADMIN, &format!("/api/projects/1/requirements/{id}")).await;
    assert_eq!(status, Status::Ok, "{body}");
    body
}

async fn transition(client: &Client, user: i32, id: i64, body: Value) -> (Status, Value) {
    send_json(
        client,
        user,
        Post,
        &format!("/api/projects/1/requirements/{id}/transition"),
        body,
    )
    .await
}

#[rocket::async_test]
async fn existing_project_keeps_legacy_rules_until_it_adopts_the_workflow() {
    let client = test_client().await;
    let (status, document) =
        get_json(&client, AUTHOR, "/api/projects/1/requirement-workflow").await;
    assert_eq!(status, Status::Ok, "{document}");
    assert_eq!(document["enabled"], json!(false));
    assert_eq!(document["states"].as_array().unwrap().len(), 6);

    // Template is a proposal only: nothing is stored.
    let (_, template) = get_json(
        &client,
        ADMIN,
        "/api/projects/1/requirement-workflow/template",
    )
    .await;
    let titles: Vec<&str> = template["states"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["title"].as_str().unwrap())
        .collect();
    assert!(
        titles.contains(&"In review") && titles.contains(&"Verified"),
        "{titles:?}"
    );
    let (_, still) = get_json(&client, ADMIN, "/api/projects/1/requirement-workflow").await;
    assert_eq!(still["enabled"], json!(false));
    assert!(still["transitions"].as_array().unwrap().is_empty());

    // Without a workflow the transition endpoint refuses and lists no moves.
    let (status, created) = create_requirement(&client, ADMIN, 1).await;
    assert_eq!(status, Status::Ok, "{created}");
    let id = created["id"].as_i64().unwrap();
    let (status, moves) = get_json(
        &client,
        ADMIN,
        &format!("/api/projects/1/requirements/{id}/transitions"),
    )
    .await;
    assert_eq!(status, Status::Ok, "{moves}");
    assert_eq!(moves["workflow_enabled"], json!(false));
    let (status, _) = transition(&client, ADMIN, id, json!({"to_status_id": 2})).await;
    assert_eq!(status, Status::UnprocessableEntity);
}

#[rocket::async_test]
async fn only_configuration_managers_save_the_workflow() {
    let client = test_client().await;
    let (_, template) = get_json(
        &client,
        ADMIN,
        "/api/projects/1/requirement-workflow/template",
    )
    .await;
    let (status, _) = send_json(
        &client,
        AUTHOR,
        Put,
        "/api/projects/1/requirement-workflow",
        template,
    )
    .await;
    assert_eq!(status, Status::Forbidden);
}

#[rocket::async_test]
async fn an_invalid_workflow_is_refused_with_its_issues() {
    let client = test_client().await;
    let (_, mut template) = get_json(
        &client,
        ADMIN,
        "/api/projects/1/requirement-workflow/template",
    )
    .await;
    template["enabled"] = json!(true);
    for state in template["states"].as_array_mut().unwrap() {
        state["is_initial"] = json!(false);
    }
    let (status, checked) = send_json(
        &client,
        ADMIN,
        Post,
        "/api/projects/1/requirement-workflow/validate",
        template.clone(),
    )
    .await;
    assert_eq!(status, Status::Ok);
    assert_eq!(checked["can_enable"], json!(false));
    assert!(
        checked["issues"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["code"] == "no_initial")
    );
    let (status, body) = send_json(
        &client,
        ADMIN,
        Put,
        "/api/projects/1/requirement-workflow",
        template,
    )
    .await;
    assert_eq!(status, Status::UnprocessableEntity, "{body}");
}

#[rocket::async_test]
async fn moves_follow_the_workflow_and_set_approval() {
    let client = test_client().await;
    let workflow = enable_default_workflow(&client).await;
    let draft = state_id(&workflow, "Draft");
    let in_review = state_id(&workflow, "In review");
    let approved = state_id(&workflow, "Approved");
    let rejected = state_id(&workflow, "Rejected");

    // New requirements start in the initial state, for authors too.
    let (status, _) = create_requirement(&client, AUTHOR, approved).await;
    assert_eq!(status, Status::UnprocessableEntity);
    let (status, created) = create_requirement(&client, AUTHOR, draft).await;
    assert_eq!(status, Status::Ok, "{created}");
    let id = created["id"].as_i64().unwrap();

    // A move that is not in the workflow names the allowed targets.
    let (status, body) = transition(&client, AUTHOR, id, json!({"to_status_id": approved})).await;
    assert_eq!(status, Status::UnprocessableEntity);
    assert!(
        body["message"].as_str().unwrap().contains("In review"),
        "{body}"
    );

    // The author submits for review.
    let (status, body) = transition(&client, AUTHOR, id, json!({"to_status_id": in_review})).await;
    assert_eq!(status, Status::Ok, "{body}");
    assert_eq!(
        requirement(&client, id).await["status_id"],
        json!(in_review)
    );

    // Approval is reserved to reviewers; the author is told so.
    let (_, listed) = get_json(
        &client,
        AUTHOR,
        &format!("/api/projects/1/requirements/{id}/transitions"),
    )
    .await;
    let approve = listed["moves"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["to_state"]["status_id"] == json!(approved))
        .expect("approve move");
    assert_eq!(approve["allowed"], json!(false));
    let (status, _) = transition(&client, AUTHOR, id, json!({"to_status_id": approved})).await;
    assert_eq!(status, Status::Forbidden);

    // Reject asks for a reason.
    let (status, _) = transition(&client, ADMIN, id, json!({"to_status_id": rejected})).await;
    assert_eq!(status, Status::UnprocessableEntity);

    // A stale version is a conflict.
    let (status, _) = transition(
        &client,
        ADMIN,
        id,
        json!({"to_status_id": approved, "expected_version_id": -1}),
    )
    .await;
    assert_eq!(status, Status::Conflict);

    // The reviewer approves: the new version carries the approval.
    let (status, body) = transition(&client, ADMIN, id, json!({"to_status_id": approved})).await;
    assert_eq!(status, Status::Ok, "{body}");
    let current = requirement(&client, id).await;
    assert_eq!(current["status_id"], json!(approved));
    assert_eq!(current["approval_state"], json!("approved"));
}

#[rocket::async_test]
async fn edits_land_in_the_state_the_workflow_names() {
    let client = test_client().await;
    let workflow = enable_default_workflow(&client).await;
    let draft = state_id(&workflow, "Draft");
    let in_review = state_id(&workflow, "In review");
    let approved = state_id(&workflow, "Approved");

    let (_, created) = create_requirement(&client, ADMIN, draft).await;
    let id = created["id"].as_i64().unwrap();
    for target in [in_review, approved] {
        let (status, body) = transition(&client, ADMIN, id, json!({"to_status_id": target})).await;
        assert_eq!(status, Status::Ok, "{body}");
    }

    // Editing an approved requirement sends it back to review, as a draft.
    let path = format!("/api/projects/1/requirements/{id}");
    let (status, body) = send_json(
        &client,
        AUTHOR,
        Patch,
        &path,
        json!({"description": "The satellite shall downlink telemetry every pass."}),
    )
    .await;
    assert_eq!(status, Status::Ok, "{body}");
    let current = requirement(&client, id).await;
    assert_eq!(current["status_id"], json!(in_review));
    assert_eq!(current["approval_state"], json!("draft"));

    // A status-only patch is a move and obeys the same rules.
    let (status, _) = send_json(
        &client,
        AUTHOR,
        Patch,
        &path,
        json!({"status_id": approved}),
    )
    .await;
    assert_eq!(status, Status::Forbidden);
    let (status, body) =
        send_json(&client, ADMIN, Patch, &path, json!({"status_id": approved})).await;
    assert_eq!(status, Status::Ok, "{body}");
    assert_eq!(
        requirement(&client, id).await["approval_state"],
        json!("approved")
    );
}

#[rocket::async_test]
async fn verified_edits_need_a_change_kind() {
    let client = test_client().await;
    let workflow = enable_default_workflow(&client).await;
    let draft = state_id(&workflow, "Draft");
    let in_review = state_id(&workflow, "In review");
    let approved = state_id(&workflow, "Approved");
    let verified = state_id(&workflow, "Verified");

    // Verified needs a closed close-out; this test reaches it without one.
    let mut document = workflow.clone();
    for state in document["states"].as_array_mut().unwrap() {
        state["requires_closed_out"] = json!(false);
    }
    let (status, body) = send_json(
        &client,
        ADMIN,
        Put,
        "/api/projects/1/requirement-workflow",
        document,
    )
    .await;
    assert_eq!(status, Status::Ok, "{body}");

    let (_, created) = create_requirement(&client, ADMIN, draft).await;
    let id = created["id"].as_i64().unwrap();
    for target in [in_review, approved, verified] {
        let (status, body) = transition(&client, ADMIN, id, json!({"to_status_id": target})).await;
        assert_eq!(status, Status::Ok, "{body}");
    }

    let path = format!("/api/projects/1/requirements/{id}");
    let edit = |kind: Option<&str>, reason: Option<&str>| {
        json!({
            "title": "Telemetry downlink (rev)",
            "change_kind": kind,
            "change_reason": reason,
        })
    };
    let (status, body) = send_json(&client, ADMIN, Patch, &path, edit(None, None)).await;
    assert_eq!(status, Status::UnprocessableEntity);
    assert!(
        body["message"].as_str().unwrap().contains("Editorial"),
        "{body}"
    );

    // Editorial edits keep approval but need a reviewer and a reason.
    let (status, _) = send_json(
        &client,
        AUTHOR,
        Patch,
        &path,
        edit(Some("Editorial"), Some("typo")),
    )
    .await;
    assert_eq!(status, Status::Forbidden);
    let (status, _) = send_json(&client, ADMIN, Patch, &path, edit(Some("Editorial"), None)).await;
    assert_eq!(status, Status::UnprocessableEntity);
    let (status, body) = send_json(
        &client,
        ADMIN,
        Patch,
        &path,
        edit(Some("Editorial"), Some("typo")),
    )
    .await;
    assert_eq!(status, Status::Ok, "{body}");
    let current = requirement(&client, id).await;
    assert_eq!(current["status_id"], json!(approved));
    assert_eq!(current["approval_state"], json!("approved"));
}

#[rocket::async_test]
async fn legacy_approval_becomes_the_matching_move() {
    let client = test_client().await;
    let workflow = enable_default_workflow(&client).await;
    let draft = state_id(&workflow, "Draft");
    let in_review = state_id(&workflow, "In review");
    let approved = state_id(&workflow, "Approved");

    let (_, created) = create_requirement(&client, ADMIN, draft).await;
    let id = created["id"].as_i64().unwrap();
    let version = requirement(&client, id).await["current_version_id"]
        .as_i64()
        .unwrap();

    // From Draft no move grants approval.
    let (status, _) = send_json(
        &client,
        ADMIN,
        Put,
        &format!("/api/projects/1/requirements/{id}/versions/{version}/approval"),
        json!({"state": "approved"}),
    )
    .await;
    assert_eq!(status, Status::UnprocessableEntity);

    transition(&client, ADMIN, id, json!({"to_status_id": in_review})).await;
    let version = requirement(&client, id).await["current_version_id"]
        .as_i64()
        .unwrap();
    let (status, body) = send_json(
        &client,
        ADMIN,
        Put,
        &format!("/api/projects/1/requirements/{id}/versions/{version}/approval"),
        json!({"state": "approved"}),
    )
    .await;
    assert_eq!(status, Status::Ok, "{body}");
    assert_eq!(body["approval_state"], json!("approved"));
    assert_eq!(requirement(&client, id).await["status_id"], json!(approved));
}

#[rocket::async_test]
async fn statuses_in_use_cannot_be_removed() {
    let client = test_client().await;
    let workflow = enable_default_workflow(&client).await;
    let draft = state_id(&workflow, "Draft");
    create_requirement(&client, ADMIN, draft).await;

    // Add a custom state, then try to drop a state with requirements.
    let mut document = workflow.clone();
    document["states"].as_array_mut().unwrap().push(json!({
        "key": "new:blocked",
        "title": "Blocked",
        "tag": "Blk",
        "approval_level": "draft",
    }));
    document["transitions"].as_array_mut().unwrap().push(json!({
        "from_key": draft.to_string(),
        "to_key": "new:blocked",
        "kind": "move",
        "label": "Block",
    }));
    document["transitions"].as_array_mut().unwrap().push(json!({
        "from_key": "new:blocked",
        "to_key": draft.to_string(),
        "kind": "move",
        "label": "Unblock",
    }));
    let (status, saved) = send_json(
        &client,
        ADMIN,
        Put,
        "/api/projects/1/requirement-workflow",
        document,
    )
    .await;
    assert_eq!(status, Status::Ok, "{saved}");
    let blocked = state_id(&saved, "Blocked");
    assert!(blocked > 0);

    // Removing the custom state (unused) works; removing Draft does not.
    let blocked_key = json!(blocked.to_string());
    let mut without_blocked = saved.clone();
    without_blocked["states"]
        .as_array_mut()
        .unwrap()
        .retain(|s| s["status_id"] != json!(blocked));
    without_blocked["transitions"]
        .as_array_mut()
        .unwrap()
        .retain(|t| t["from_key"] != blocked_key && t["to_key"] != blocked_key);
    let (status, body) = send_json(
        &client,
        ADMIN,
        Put,
        "/api/projects/1/requirement-workflow",
        without_blocked,
    )
    .await;
    assert_eq!(status, Status::Ok, "{body}");
    assert!(
        body["states"]
            .as_array()
            .unwrap()
            .iter()
            .all(|s| s["title"] != "Blocked")
    );
}

const POLICY: &str = "/api/projects/1/approval-policy";

/// Both users are reviewers and authors cannot approve their own versions.
async fn separate_authors(client: &Client) {
    for (path, body) in [
        (
            "/api/projects/1/reviewers",
            json!({ "user_ids": [ADMIN, AUTHOR] }),
        ),
        (POLICY, json!({ "author_cannot_approve": true })),
    ] {
        let (status, saved) = send_json(client, ADMIN, Put, path, body).await;
        assert_eq!(status, Status::Ok, "{saved}");
    }
}

async fn approve(client: &Client, user: i32, id: i64, state: &str) -> (Status, Value) {
    let version = &requirement(client, id).await["current_version_id"];
    send_json(
        client,
        user,
        Put,
        &format!("/api/projects/1/requirements/{id}/versions/{version}/approval"),
        json!({ "state": state }),
    )
    .await
}

async fn name_author(client: &Client, id: i64, author: i32) {
    let (status, body) = send_json(
        client,
        ADMIN,
        Patch,
        &format!("/api/projects/1/requirements/{id}"),
        json!({ "author_id": author }),
    )
    .await;
    assert_eq!(status, Status::Ok, "{body}");
}

#[rocket::async_test]
async fn the_approval_rule_is_off_by_default_and_needs_configuration_rights() {
    let client = test_client().await;
    let off = json!({ "author_cannot_approve": false });
    let on = json!({ "author_cannot_approve": true });
    assert_eq!(
        get_json(&client, AUTHOR, POLICY).await,
        (Status::Ok, off.clone())
    );

    let (status, _) = send_json(&client, AUTHOR, Put, POLICY, on.clone()).await;
    assert_eq!(status, Status::Forbidden);
    assert_eq!(get_json(&client, ADMIN, POLICY).await.1, off);

    for body in [&on, &on, &off] {
        let (status, saved) = send_json(&client, ADMIN, Put, POLICY, body.clone()).await;
        assert_eq!((status, &saved), (Status::Ok, body));
        assert_eq!(&get_json(&client, AUTHOR, POLICY).await.1, body);
    }

    // Each change is in the activity log; saving the same value is not one.
    let state = client.rocket().state::<TestAppState>().unwrap();
    let logged: Vec<Option<String>> = state
        .repo_read()
        .inner_repo()
        .logs
        .iter()
        .filter(|log| {
            log.description
                .as_deref()
                .is_some_and(|d| d.starts_with("Approval rule"))
        })
        .map(|log| log.new_values.clone())
        .collect();
    assert_eq!(logged, [Some(on.to_string()), Some(off.to_string())]);
}

#[rocket::async_test]
async fn authors_cannot_approve_their_own_version_when_the_project_says_so() {
    let client = test_client().await;
    separate_authors(&client).await;
    let (status, created) = create_requirement(&client, ADMIN, 1).await;
    assert_eq!(status, Status::Ok, "{created}");
    let id = created["id"].as_i64().unwrap();

    // Marking as reviewed stays possible; approving does not, on either route.
    assert_eq!(approve(&client, ADMIN, id, "reviewed").await.0, Status::Ok);
    let (status, body) = approve(&client, ADMIN, id, "approved").await;
    assert_eq!(status, Status::Forbidden);
    assert!(
        body["message"].as_str().unwrap().contains("whoever wrote"),
        "{body}"
    );
    let version = &requirement(&client, id).await["current_version_id"];
    let (status, _) = send_json(
        &client,
        ADMIN,
        Put,
        &format!("/api/requirements/{id}/versions/{version}/approval"),
        json!({ "state": "approved" }),
    )
    .await;
    assert_eq!(status, Status::Forbidden);
    let (status, body) = approve(&client, AUTHOR, id, "approved").await;
    assert_eq!(status, Status::Ok, "{body}");

    // Naming someone else as author does not help whoever wrote it.
    let (_, created) = create_requirement(&client, ADMIN, 1).await;
    let id = created["id"].as_i64().unwrap();
    name_author(&client, id, AUTHOR).await;
    approve(&client, AUTHOR, id, "reviewed").await;
    for user in [ADMIN, AUTHOR] {
        let (status, _) = approve(&client, user, id, "approved").await;
        assert_eq!(status, Status::Forbidden, "user {user}");
    }

    // Without the rule, nothing changes from before.
    send_json(
        &client,
        ADMIN,
        Put,
        POLICY,
        json!({ "author_cannot_approve": false }),
    )
    .await;
    let (status, body) = approve(&client, ADMIN, id, "approved").await;
    assert_eq!(status, Status::Ok, "{body}");
}

#[rocket::async_test]
async fn workflow_moves_respect_the_approval_rule() {
    let client = test_client().await;
    let workflow = enable_default_workflow(&client).await;
    separate_authors(&client).await;
    let draft = state_id(&workflow, "Draft");
    let in_review = state_id(&workflow, "In review");
    let approved = state_id(&workflow, "Approved");

    let (status, created) = create_requirement(&client, ADMIN, draft).await;
    assert_eq!(status, Status::Ok, "{created}");
    let id = created["id"].as_i64().unwrap();
    // Someone else submits it: the move is not a new text by that person.
    let (status, body) =
        transition(&client, AUTHOR, id, json!({ "to_status_id": in_review })).await;
    assert_eq!(status, Status::Ok, "{body}");

    let allowed = async |user: i32| {
        let path = format!("/api/projects/1/requirements/{id}/transitions");
        let (_, moves) = get_json(&client, user, &path).await;
        let moves = moves["moves"].as_array().cloned().unwrap_or_default();
        let found = moves
            .into_iter()
            .find(|m| m["to_state"]["status_id"] == json!(approved))
            .expect("a move to Approved");
        (found["allowed"].clone(), found["blocked_reason"].clone())
    };
    let (can, why) = allowed(ADMIN).await;
    assert_eq!(can, json!(false));
    assert!(why.as_str().unwrap().contains("whoever wrote"), "{why}");
    assert_eq!(allowed(AUTHOR).await.0, json!(true));

    let (status, _) = transition(&client, ADMIN, id, json!({ "to_status_id": approved })).await;
    assert_eq!(status, Status::Forbidden);
    assert_eq!(
        approve(&client, ADMIN, id, "approved").await.0,
        Status::Forbidden
    );
    let (status, body) = transition(&client, AUTHOR, id, json!({ "to_status_id": approved })).await;
    assert_eq!(status, Status::Ok, "{body}");

    // The mover of someone else's text does not become its author, and the
    // writer stays known after the move even when the author field names another.
    let (_, created) = create_requirement(&client, ADMIN, draft).await;
    let id = created["id"].as_i64().unwrap();
    name_author(&client, id, AUTHOR).await;
    transition(&client, AUTHOR, id, json!({ "to_status_id": in_review })).await;
    for user in [ADMIN, AUTHOR] {
        let (status, body) =
            transition(&client, user, id, json!({ "to_status_id": approved })).await;
        assert_eq!(status, Status::Forbidden, "user {user}: {body}");
    }
}
