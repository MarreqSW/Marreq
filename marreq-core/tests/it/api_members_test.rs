// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Marreq

//! Who may be added to projects and groups, the last Admin, and the audit log
//! of those changes, through the full API router.

#![cfg(feature = "test-helpers")]

use chrono::NaiveDateTime;
use marreq_core::app::AppState;
use marreq_core::auth::session::test_session_cookie_for;
use marreq_core::models::*;
use marreq_core::permissions::{ROLE_ADMIN, ROLE_VIEWER};
use marreq_core::repository::{CacheRepository, diesel_repo_mock::DieselRepoMock};
use marreq_core::status_enums::ProjectStatus;
use rocket::http::{ContentType, Method, Status};
use rocket::local::asynchronous::Client;
use serde_json::{Value, json};
use std::sync::{Arc, RwLock};

type TestAppState = AppState<CacheRepository<DieselRepoMock>>;

const LEAD: i32 = 1; // Admin of both projects, Owner of the group
const VIEWER: i32 = 2;
const COLLEAGUE: i32 = 3; // member of OTHER only
const STRANGER: i32 = 4; // shares nothing with LEAD
const SITE_ADMIN: i32 = 5;
const NOBODY: i32 = 99; // no such account

const PROJECT: i32 = 3;
const OTHER: i32 = 4;
const GROUP: i32 = 7;

fn project(id: i32) -> Project {
    Project {
        id,
        name: format!("Project {id}"),
        description: None,
        creation_date: None,
        update_date: None,
        status: ProjectStatus::Active,
        owner_id: Some(LEAD),
        slug: format!("project-{id}"),
        group_id: None,
        archived_at: None,
        archived_by: None,
    }
}

fn repo() -> DieselRepoMock {
    let now = NaiveDateTime::default();
    let mut repo = DieselRepoMock::default();
    for (id, name) in [
        (LEAD, "lead"),
        (VIEWER, "viewer"),
        (COLLEAGUE, "colleague"),
        (STRANGER, "stranger"),
        (SITE_ADMIN, "root"),
    ] {
        let mut user = DieselRepoMock::make_user(id, name, "");
        user.is_admin = id == SITE_ADMIN;
        repo.users.insert(id, user);
    }
    for id in [PROJECT, OTHER] {
        repo.projects.insert(id, project(id));
    }
    for (project_id, user_id, role) in [
        (PROJECT, LEAD, ROLE_ADMIN),
        (PROJECT, VIEWER, ROLE_VIEWER),
        (OTHER, LEAD, ROLE_ADMIN),
        (OTHER, COLLEAGUE, ROLE_VIEWER),
    ] {
        repo.project_members.push(ProjectMember {
            project_id,
            user_id,
            role,
            created_at: now,
            updated_at: now,
        });
    }
    repo.groups.insert(
        GROUP,
        Group {
            id: GROUP,
            name: "Avionics".into(),
            slug: "avionics".into(),
            description: None,
            owner_id: Some(LEAD),
            created_at: now,
            updated_at: now,
        },
    );
    repo.group_members.push(GroupMember {
        group_id: GROUP,
        user_id: LEAD,
        role: 1,
        created_at: now,
        updated_at: now,
    });
    repo
}

async fn client() -> Client {
    marreq_core::deployment::install_test_server_mode();
    let state: TestAppState = AppState {
        repo: Arc::new(RwLock::new(CacheRepository::new(repo(), 0))),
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

async fn send(
    client: &Client,
    actor: i32,
    method: Method,
    uri: String,
    body: Value,
) -> (Status, Value) {
    let cookie = test_session_cookie_for(
        client.rocket().state::<TestAppState>().expect("state"),
        actor,
    );
    let response = client
        .req(method, uri)
        .header(ContentType::JSON)
        .private_cookie(cookie)
        .body(body.to_string())
        .dispatch()
        .await;
    let status = response.status();
    (status, response.into_json().await.unwrap_or(Value::Null))
}

async fn set_role(client: &Client, actor: i32, user_id: i32, role: i32) -> (Status, Value) {
    let uri = format!("/api/projects/{PROJECT}/members/{user_id}");
    send(client, actor, Method::Put, uri, json!({ "role": role })).await
}

/// Actor, project, entity and description of every entry, oldest first.
fn audit(client: &Client) -> Vec<(i32, Option<i32>, String, String)> {
    let state = client.rocket().state::<TestAppState>().expect("state");
    let repo = state.repo.read().expect("lock");
    repo.inner_repo()
        .logs
        .iter()
        .map(|l| {
            (
                l.user_id,
                l.project_id,
                l.entity_type.clone(),
                l.description.clone().unwrap_or_default(),
            )
        })
        .collect()
}

#[rocket::async_test]
async fn the_last_admin_cannot_be_demoted_or_removed() {
    let client = client().await;
    for actor in [LEAD, SITE_ADMIN] {
        let (status, body) = set_role(&client, actor, LEAD, ROLE_VIEWER).await;
        assert_eq!(status, Status::BadRequest);
        assert!(body["message"].as_str().unwrap().contains("last Admin"));
    }
    let uri = format!("/api/projects/{PROJECT}/members/{LEAD}");
    let (status, _) = send(&client, LEAD, Method::Delete, uri, Value::Null).await;
    assert_eq!(status, Status::BadRequest);
    assert!(audit(&client).is_empty());

    // Keeping the role is no demotion, and with a second Admin it is allowed.
    assert_eq!(
        set_role(&client, LEAD, LEAD, ROLE_ADMIN).await.0,
        Status::Ok
    );
    assert_eq!(
        set_role(&client, LEAD, VIEWER, ROLE_ADMIN).await.0,
        Status::Ok
    );
    assert_eq!(
        set_role(&client, LEAD, LEAD, ROLE_VIEWER).await.0,
        Status::Ok
    );
}

#[rocket::async_test]
async fn adding_by_id_does_not_reveal_accounts() {
    for uri in [
        format!("/api/projects/{PROJECT}/members"),
        format!("/api/groups/{GROUP}/members"),
    ] {
        let client = client().await;
        let add = |actor, user_id| {
            send(
                &client,
                actor,
                Method::Put,
                format!("{uri}/{user_id}"),
                json!({ "role": 4 }),
            )
        };
        let hidden = add(LEAD, STRANGER).await;
        assert_eq!(hidden.0, Status::NotFound, "{uri}");
        assert_eq!(hidden, add(LEAD, NOBODY).await, "{uri}");

        assert_eq!(add(LEAD, COLLEAGUE).await.0, Status::Ok, "{uri}");
        assert_eq!(add(SITE_ADMIN, STRANGER).await.0, Status::Ok, "{uri}");
        // Now a member, so the manager can change the role.
        assert_eq!(add(LEAD, STRANGER).await.0, Status::Ok, "{uri}");
    }
}

#[rocket::async_test]
async fn only_a_site_admin_creates_a_group_for_someone_else() {
    let client = client().await;
    let create = |actor, name: &str, owner_id: Option<i32>| {
        send(
            &client,
            actor,
            Method::Post,
            "/api/groups".into(),
            json!({ "name": name, "description": null, "owner_id": owner_id }),
        )
    };
    assert_eq!(
        create(LEAD, "Alpha", Some(VIEWER)).await.0,
        Status::Forbidden
    );
    for (actor, name, owner_id, expected) in [
        (LEAD, "Bravo", None, LEAD),
        (LEAD, "Charlie", Some(LEAD), LEAD),
        (SITE_ADMIN, "Delta", Some(VIEWER), VIEWER),
    ] {
        let (status, body) = create(actor, name, owner_id).await;
        assert_eq!(status, Status::Ok, "{name}");
        assert_eq!(body["owner_id"], expected, "{name}");
    }
}

#[rocket::async_test]
async fn changes_of_members_and_reviewers_are_recorded() {
    let client = client().await;
    let member = |user_id| format!("/api/projects/{PROJECT}/members/{user_id}");
    let group_member = format!("/api/groups/{GROUP}/members/{COLLEAGUE}");
    let reviewers = format!("/api/projects/{PROJECT}/reviewers");
    let steps = [
        (Method::Put, member(COLLEAGUE), json!({ "role": 3 })),
        (Method::Put, member(COLLEAGUE), json!({ "role": 2 })),
        (Method::Put, member(COLLEAGUE), json!({ "role": 2 })), // no change, no entry
        (
            Method::Put,
            reviewers.clone(),
            json!({ "user_ids": [COLLEAGUE] }),
        ),
        (Method::Put, reviewers, json!({ "user_ids": [COLLEAGUE] })),
        (Method::Delete, member(COLLEAGUE), Value::Null),
        (Method::Put, group_member.clone(), json!({ "role": 4 })),
        (Method::Put, group_member.clone(), json!({ "role": 2 })),
        (Method::Delete, group_member, Value::Null),
    ];
    for (step, (method, uri, body)) in steps.into_iter().enumerate() {
        let (status, _) = send(&client, LEAD, method, uri, body).await;
        assert!(status.class().is_success(), "step {step}: {status}");
    }

    let on_project = |text: &str| (LEAD, Some(PROJECT), "PROJECT".to_string(), text.to_string());
    let on_group = |text: &str| (LEAD, None, "GROUP".to_string(), text.to_string());
    assert_eq!(
        audit(&client),
        [
            on_project("'colleague' added to the project as Author"),
            on_project("Role of 'colleague' changed from Author to Reviewer"),
            on_project("Project reviewers: colleague"),
            on_project("'colleague' removed from the project"),
            on_group("'colleague' added to the group as Viewer"),
            on_group("Role of 'colleague' changed from Viewer to Maintainer"),
            on_group("'colleague' removed from the group"),
        ]
    );
}
