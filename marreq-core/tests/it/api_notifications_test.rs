// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Marreq

//! Project notification subscriptions: only for projects the user can read.

#![cfg(feature = "test-helpers")]

use rocket::http::{ContentType, Status};
use rocket::local::asynchronous::Client;
use serde_json::{Value, json};

use crate::api_project_bundle_test::test_support::{bundle_repo, session_cookie, test_client};

const VIEWER: i32 = 2;
/// Has an account but is not a member of project 1.
const OUTSIDER: i32 = 3;
const PREFERENCE: &str = "/api/notifications/preferences/1";

async fn subscribe(client: &Client, user_id: i32) -> Status {
    client
        .put(PREFERENCE)
        .private_cookie(session_cookie(client, user_id))
        .header(ContentType::JSON)
        .body(json!({ "notify_in_app": true, "notify_email": true }).to_string())
        .dispatch()
        .await
        .status()
}

async fn subscriptions(client: &Client, user_id: i32) -> usize {
    let response = client
        .get("/api/notifications/preferences")
        .private_cookie(session_cookie(client, user_id))
        .dispatch()
        .await;
    let body: Value = response.into_json().await.unwrap();
    body.as_array().unwrap().len()
}

#[rocket::async_test]
async fn only_project_members_can_subscribe() {
    let client = test_client(bundle_repo()).await;

    assert_eq!(subscribe(&client, OUTSIDER).await, Status::Forbidden);
    assert_eq!(subscriptions(&client, OUTSIDER).await, 0);

    assert_eq!(subscribe(&client, VIEWER).await, Status::Ok);
    assert_eq!(subscriptions(&client, VIEWER).await, 1);
}

#[rocket::async_test]
async fn a_subscription_can_always_be_removed() {
    let client = test_client(bundle_repo()).await;
    let response = client
        .delete(PREFERENCE)
        .private_cookie(session_cookie(&client, OUTSIDER))
        .dispatch()
        .await;
    assert_eq!(response.status(), Status::Ok);
}

#[rocket::async_test]
async fn the_number_of_notifications_per_request_is_bounded() {
    use marreq_core::models::NewNotification;
    use marreq_core::repository::NotificationRepository;

    let mut repo = bundle_repo();
    for n in 0..205 {
        repo.insert_notification(&NewNotification {
            user_id: VIEWER,
            project_id: Some(1),
            entity_type: Some("requirement".into()),
            entity_id: Some(1),
            notification_type: "test".into(),
            title: format!("Notification {n}"),
            body: None,
            actor_id: None,
        })
        .unwrap();
    }
    let client = test_client(repo).await;
    for (query, expected) in [("", 50), ("?limit=1000000", 200), ("?limit=-5", 1)] {
        let response = client
            .get(format!("/api/notifications{query}"))
            .private_cookie(session_cookie(&client, VIEWER))
            .dispatch()
            .await;
        assert_eq!(response.status(), Status::Ok);
        let items: Vec<Value> = response.into_json().await.unwrap();
        assert_eq!(items.len(), expected, "{query}");
    }
}
