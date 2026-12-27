// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Marreq

//! Delegated OAuth scope matrix for the project routes the MCP server wraps (#416, E0).
//! Production-path delegated OAuth tests. Set `MARREQ_TEST_DATABASE_URL` to a
//! migrated, disposable PostgreSQL database; the test truncates application data.

#![cfg(not(feature = "test-helpers"))]

use chrono::{Duration, Utc};
use diesel::connection::SimpleConnection;
use diesel::pg::PgConnection;
use diesel::prelude::*;
use diesel::sql_types::{Array, Integer, Text};
use marreq_core::app::AppState;
use marreq_core::auth::delegated::hash_secret;
use marreq_core::repository::ProjectMembersRepository;
use rocket::http::{ContentType, Header, Status};
use rocket::local::asynchronous::Client;
use serde_json::{Value, json};

#[path = "support/discussion_workflow.rs"]
mod discussion_workflow;

struct TestMode;
impl marreq_core::deployment::DeploymentMode for TestMode {
    fn name(&self) -> &'static str {
        "server"
    }
    fn allows_self_registration(&self) -> bool {
        false
    }
    fn requires_email_verification(&self) -> bool {
        false
    }
    fn allows_admin_promotion(&self) -> bool {
        true
    }
    fn assigns_personal_workspace(&self) -> bool {
        false
    }
}
static TEST_MODE: TestMode = TestMode;

#[derive(QueryableByName)]
struct InsertedId {
    #[diesel(sql_type = Integer)]
    id: i32,
}

fn insert_token(
    conn: &mut PgConnection,
    raw: &str,
    user_id: i32,
    scopes: &[&str],
    expired: bool,
    revoked: bool,
) -> i32 {
    let client_id = format!("client-{raw}");
    diesel::sql_query("INSERT INTO oauth_clients (client_id,name,redirect_uris) VALUES ($1,$2,'[\"http://localhost/callback\"]'::jsonb)")
        .bind::<Text, _>(&client_id).bind::<Text, _>(&client_id).execute(conn).unwrap();
    let scope_values = scopes.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    let grant = diesel::sql_query("INSERT INTO oauth_grants (user_id,client_id,scopes,resource,revoked_at) VALUES ($1,$2,$3,$4,CASE WHEN $5='yes' THEN NOW() ELSE NULL END) RETURNING id")
        .bind::<Integer, _>(user_id).bind::<Text, _>(&client_id)
        .bind::<Array<Text>, _>(&scope_values).bind::<Text, _>("http://localhost:8080/mcp")
        .bind::<Text, _>(if revoked { "yes" } else { "no" })
        .get_result::<InsertedId>(conn).unwrap();
    let expiry = if expired {
        Utc::now().naive_utc() - Duration::minutes(1)
    } else {
        Utc::now().naive_utc() + Duration::hours(1)
    };
    diesel::sql_query("INSERT INTO oauth_access_tokens (token_hash,grant_id,client_id,scopes,resource,expires_at) VALUES ($1,$2,$3,$4,$5,$6)")
        .bind::<Text, _>(hash_secret(raw)).bind::<Integer, _>(grant.id).bind::<Text, _>(&client_id)
        .bind::<Array<Text>, _>(&scope_values).bind::<Text, _>("http://localhost:8080/mcp")
        .bind::<diesel::sql_types::Timestamp, _>(expiry).execute(conn).unwrap();
    grant.id
}

fn bearer(raw: &str) -> Header<'static> {
    Header::new("Authorization", format!("Bearer {raw}"))
}

const RES_BASE: &str = "/api/projects/1";

async fn status_of(
    client: &Client,
    method: &str,
    path: &str,
    token: &str,
    body: Option<serde_json::Value>,
    key: Option<&str>,
) -> (Status, String) {
    let recorded_body = body.clone();
    let mut request = match method {
        "GET" => client.get(path.to_owned()),
        "POST" => client.post(path.to_owned()),
        "DELETE" => client.delete(path.to_owned()),
        "PUT" => client.put(path.to_owned()),
        "PATCH" => client.patch(path.to_owned()),
        other => panic!("unsupported method {other}"),
    }
    .header(bearer(token));
    if let Some(key) = key {
        request = request.header(Header::new("Idempotency-Key", key.to_owned()));
    }
    if let Some(body) = body {
        request = request.header(ContentType::JSON).body(body.to_string());
    }
    let response = request.dispatch().await;
    let status = response.status();
    let headers: Vec<_> = response
        .headers()
        .iter()
        .map(|header| header.name().as_str().to_owned())
        .collect();
    let text = response.into_string().await.unwrap_or_default();
    if let Ok(output) = std::env::var("MARREQ_CONTRACT_TRANSCRIPT") {
        use std::io::Write;
        let record = serde_json::json!({
            "method": method, "path": path, "status": status.code,
            "request": recorded_body, "headers": headers,
            "response": serde_json::from_str::<serde_json::Value>(&text).unwrap_or(serde_json::Value::Null),
        });
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(output)
            .expect("contract transcript");
        file.write_all(format!("{record}\n").as_bytes())
            .expect("record actual Rocket exchange");
    }
    (status, text)
}

#[rocket::async_test]
async fn delegated_scopes_gate_the_routes_wrapped_by_mcp_tools() {
    let Ok(database_url) = std::env::var("MARREQ_TEST_DATABASE_URL") else {
        eprintln!(
            "skipping PostgreSQL OAuth integration test: set MARREQ_TEST_DATABASE_URL to a disposable migrated database to run it"
        );
        return;
    };
    // SAFETY: this is the only test in its binary and it runs before any Rocket
    // instance, database connection or other thread that reads the environment exists.
    unsafe {
        std::env::set_var("DATABASE_URL", &database_url);
        std::env::set_var(
            "ROCKET_DATABASES",
            format!(r#"{{my_db={{url="{database_url}",pool_size=2}}}}"#),
        );
        std::env::set_var("MARREQ_PUBLIC_BASE_URL", "http://localhost:8080");
        std::env::set_var("MARREQ_MCP_PUBLIC_URL", "http://localhost:8080/mcp/");
        std::env::set_var(
            "MARREQ_MCP_AUDIT_SECRET",
            "integration-test-audit-secret-32-bytes",
        );
    }
    let mut conn = PgConnection::establish(&database_url).expect("test PostgreSQL connection");
    conn.batch_execute(
        "TRUNCATE users, projects, oauth_clients RESTART IDENTITY CASCADE;
         INSERT INTO users (id,username,name,email,password_hash,is_admin) VALUES
           (1,'manager','Manager','manager@example.test','!',false),
           (2,'author','Author','author@example.test','!',false),
           (3,'dual-admin','Dual Admin','dual-admin@example.test','!',false);
         INSERT INTO projects (id,name,description,status,owner_id,slug) VALUES
           (1,'Project A','A','active',1,'project-a'),
           (2,'Project B','B','active',NULL,'project-b');
         INSERT INTO project_members (project_id,user_id,role) VALUES (1,1,1),(1,2,3),(1,3,1),(2,3,1);
         INSERT INTO project_reviewers (project_id,user_id) VALUES (1,1);
         INSERT INTO requirement_status (id,title,description,tag,project_id,is_system) VALUES (1,'Draft','','DRAFT',1,true),(2,'Draft','','DRAFT',2,true);
         INSERT INTO categories (id,title,description,tag,project_id) VALUES (1,'General','','GEN',1),(2,'General','','GEN',2);
         INSERT INTO applicability (id,title,description,tag,project_id) VALUES (1,'All','','ALL',1),(2,'All','','ALL',2);
         INSERT INTO verification_methods (id,title,description,tag,project_id) VALUES (1,'Analysis','','AN',1);
         INSERT INTO verification_status (id,title,description,tag,project_id,is_system) VALUES (1,'Not run','','NOT_RUN',1,true);
         INSERT INTO requirements (id,project_id,stable_code) VALUES (1,1,'REQ-1'),(2,1,'REQ-2'),(3,2,'REQ-3'),(4,2,'REQ-4');
         INSERT INTO requirement_versions (id,requirement_id,title,description,status_id,author_id,reviewer_id,category_id,applicability_id,approval_state) VALUES
           (1,1,'One','D',1,1,1,1,1,'draft'),(2,2,'Two','D',1,1,1,1,1,'draft'),
           (3,3,'Three','D',2,1,1,2,2,'draft'),(4,4,'Four','D',2,1,1,2,2,'draft');
         UPDATE requirements SET current_version_id=id;
         INSERT INTO requirement_version_links (id,source_version_id,target_version_id,link_type,project_id) VALUES (500,3,4,'DERIVES_FROM',2);
         INSERT INTO verifications (id,name,reference_code,description,source,status_id,project_id,verification_method_id,author_id,reviewer_id)
           VALUES (1,'Verification','VER-1','Description','manual',1,1,1,1,1);
         SELECT setval(pg_get_serial_sequence('requirement_version_links','id'), 500);
         SELECT setval(pg_get_serial_sequence('requirements','id'), 4);
         SELECT setval(pg_get_serial_sequence('requirement_versions','id'), 4);
         SELECT setval(pg_get_serial_sequence('categories','id'), 2);
         SELECT setval(pg_get_serial_sequence('applicability','id'), 2);",
    )
    .expect("seed fixtures");
    // Isolated browser-session fixture, also used by the real HTTP smoke test.
    let password_hash =
        marreq_core::auth::password::hash_password("Contract-only-fixture-58!z").unwrap();
    diesel::sql_query("UPDATE users SET password_hash=$1, email_verified=true WHERE id=1")
        .bind::<Text, _>(password_hash)
        .execute(&mut conn)
        .unwrap();

    for (raw, scopes) in [
        ("projects", vec!["projects:read"]),
        ("uc-read", vec!["use_cases:read"]),
        ("uc-write", vec!["use_cases:read", "use_cases:write"]),
        ("req-read", vec!["requirements:read"]),
        ("req-write", vec!["requirements:write"]),
        (
            "catalog-write",
            vec![
                "requirements:read",
                "requirements:write",
                "configuration:write",
                "requirements:approve",
                "baselines:read",
                "baselines:write",
            ],
        ),
        ("trace-read", vec!["traceability:read"]),
        ("trace-write", vec!["traceability:write"]),
        ("ver-read", vec!["verifications:read"]),
        ("ver-base", vec!["verifications:read", "baselines:read"]),
        ("req-ver", vec!["requirements:read", "verifications:read"]),
    ] {
        insert_token(&mut conn, raw, 1, &scopes, false, false);
    }

    insert_token(
        &mut conn,
        "catalog-author",
        2,
        &["configuration:write", "requirements:write"],
        false,
        false,
    );
    insert_token(
        &mut conn,
        "catalog-dual",
        3,
        &["configuration:write"],
        false,
        false,
    );
    diesel::sql_query("INSERT INTO user_api_tokens (user_id, token_hash, name, project_id) VALUES (3, $1, 'catalog-project-a', 1)")
        .bind::<Text, _>(hash_secret("catalog-project-a"))
        .execute(&mut conn)
        .unwrap();

    marreq_core::config::AppConfig::install_from_env_or_exit();
    let rocket = marreq_core::app::build_with_auth(
        &TEST_MODE,
        marreq_core::auth::AuthConfig::default(),
        vec![],
        vec![],
    );
    let client = Client::tracked(rocket).await.expect("Rocket client");

    // Contract verification uses the real Rocket handlers and migrated PostgreSQL.
    // Credentials never enter the transcript; only synthetic payloads are recorded.
    for path in ["/api/meta/build", "/api/meta/deployment"] {
        let (status, _) = status_of(&client, "GET", path, "uc-read", None, None).await;
        assert_eq!(status, Status::Ok);
    }
    // patch_requirement delegates to this project-scoped REST mutation.
    let patch = serde_json::json!({
        "title": "Updated by MCP delegate",
        "expected_version_id": 1,
        "expected_approval_state": "draft"
    });
    for (path, token, expected) in [
        (
            "/api/projects/1/requirements/1",
            "req-read",
            Status::Forbidden,
        ),
        (
            "/api/projects/1/requirements/3",
            "req-write",
            Status::NotFound,
        ),
        ("/api/projects/1/requirements/1", "req-write", Status::Ok),
        (
            "/api/projects/1/requirements/1",
            "req-write",
            Status::Conflict,
        ),
    ] {
        let (status, body) =
            status_of(&client, "PATCH", path, token, Some(patch.clone()), None).await;
        assert_eq!(status, expected, "{body}");
    }

    catalog_workflow(&client, &mut conn).await;
    let use_cases = format!("{RES_BASE}/use-cases");
    let (status, _) = status_of(&client, "GET", &use_cases, "req-read", None, None).await;
    assert_eq!(status, Status::Forbidden);
    let (status, created) = status_of(
        &client,
        "POST",
        &use_cases,
        "uc-write",
        Some(serde_json::json!({"title": "Contract use case", "primary_actor": "Tester"})),
        Some("contract-create-use-case"),
    )
    .await;
    assert_eq!(status, Status::Created, "{created}");
    let created: serde_json::Value = serde_json::from_str(&created).unwrap();
    let uc_id = created["id"].as_i64().unwrap();
    let revision = created["draft"]["revision"].as_i64().unwrap();
    let draft_path = format!("{use_cases}/{uc_id}/draft");
    let document = serde_json::json!({
        "schema": "marreq.use-case.v1", "title": "Contract use case",
        "main": [{"id": "s_test1", "text": "Verify the API contract"}]
    });
    let (status, body) = status_of(
        &client,
        "PUT",
        &draft_path,
        "uc-write",
        Some(serde_json::json!({"base_revision": revision, "document": document})),
        None,
    )
    .await;
    assert_eq!(status, Status::Ok, "{body}");
    let (status, _) = status_of(&client, "GET", &use_cases, "uc-read", None, None).await;
    assert_eq!(status, Status::Ok);
    let (status, _) = status_of(&client, "GET", &draft_path, "uc-read", None, None).await;
    assert_eq!(status, Status::Ok);

    discussion_workflow::exercise(&client, &mut conn, uc_id).await;

    // (method, path, token lacking the scope, token holding it, expected status with scope)
    let links = format!("{RES_BASE}/requirement-version-links");
    let reads: Vec<(String, &str, &str, Status)> = vec![
        (links.clone(), "req-read", "trace-read", Status::Ok),
        (
            format!("{links}/link-types"),
            "req-read",
            "trace-read",
            Status::Ok,
        ),
        (
            format!("{RES_BASE}/verifications/1/snapshots"),
            "req-read",
            "ver-read",
            Status::Ok,
        ),
        (
            format!("{RES_BASE}/members"),
            "req-read",
            "projects",
            Status::Ok,
        ),
        (
            format!("{RES_BASE}/reviewers"),
            "req-read",
            "projects",
            Status::Ok,
        ),
        (
            format!("{RES_BASE}/me/permissions"),
            "req-read",
            "projects",
            Status::Ok,
        ),
        (
            format!("{RES_BASE}/saved_views"),
            "projects",
            "req-read",
            Status::Ok,
        ),
        (
            "/api/home/attention".to_owned(),
            "req-read",
            "projects",
            Status::Ok,
        ),
        (
            format!("{RES_BASE}/requirements/1/impacted_tests"),
            "req-read",
            "req-ver",
            Status::Ok,
        ),
        (
            format!("{RES_BASE}/attachments?entity_type=requirement&entity_id=1"),
            "req-read",
            "req-ver",
            Status::Ok,
        ),
    ];
    for (path, without, with, expected) in reads {
        let (status, body) = status_of(&client, "GET", &path, without, None, None).await;
        assert_eq!(
            status,
            Status::Forbidden,
            "GET {path} with `{without}`: {body}"
        );
        let (status, body) = status_of(&client, "GET", &path, with, None, None).await;
        assert_eq!(status, expected, "GET {path} with `{with}`: {body}");
    }
    // `verifications:read` alone is not enough for baseline contents.
    let diff = format!("{RES_BASE}/baselines/1/verifications/1/diff/current");
    let (status, _) = status_of(&client, "GET", &diff, "ver-read", None, None).await;
    assert_eq!(status, Status::Forbidden);
    let (status, body) = status_of(&client, "GET", &diff, "ver-base", None, None).await;
    assert_ne!(status, Status::Forbidden, "{body}");
    assert_ne!(status, Status::Unauthorized, "{body}");
    // A snapshot diff passes the guard with `verifications:read` (the ids are unknown).
    let snap = format!("{RES_BASE}/verifications/1/snapshots/1/diff/2");
    let (status, _) = status_of(&client, "GET", &snap, "req-read", None, None).await;
    assert_eq!(status, Status::Forbidden);
    let (status, body) = status_of(&client, "GET", &snap, "ver-read", None, None).await;
    assert_ne!(status, Status::Forbidden, "{body}");

    // ask: the guard needs `requirements:read` (RAG is disabled in the test, so 400).
    let ask = format!("{RES_BASE}/requirements/ask");
    let question = serde_json::json!({ "query": "what?" });
    let (status, _) = status_of(
        &client,
        "POST",
        &ask,
        "projects",
        Some(question.clone()),
        None,
    )
    .await;
    assert_eq!(status, Status::Forbidden);
    let (status, body) = status_of(&client, "POST", &ask, "req-read", Some(question), None).await;
    assert_ne!(status, Status::Forbidden, "{body}");

    // impacted_tests refuses a requirement of another project.
    let (status, _) = status_of(
        &client,
        "GET",
        &format!("{RES_BASE}/requirements/3/impacted_tests"),
        "req-ver",
        None,
        None,
    )
    .await;
    assert_eq!(status, Status::NotFound);

    // Link create: scope gate, then idempotent replay.
    let link = serde_json::json!({
        "source_version_id": 1, "target_version_id": 2, "link_type": "DERIVES_FROM"
    });
    let (status, _) = status_of(
        &client,
        "POST",
        &links,
        "trace-read",
        Some(link.clone()),
        Some("k1"),
    )
    .await;
    assert_eq!(status, Status::Forbidden);
    let (status, first) = status_of(
        &client,
        "POST",
        &links,
        "trace-write",
        Some(link.clone()),
        Some("k1"),
    )
    .await;
    assert_eq!(status, Status::Ok, "{first}");
    let (status, replay) = status_of(
        &client,
        "POST",
        &links,
        "trace-write",
        Some(link.clone()),
        Some("k1"),
    )
    .await;
    assert_eq!(status, Status::Ok, "{replay}");
    let first: serde_json::Value = serde_json::from_str(&first).unwrap();
    let replay: serde_json::Value = serde_json::from_str(&replay).unwrap();
    assert_eq!(first["id"], replay["id"], "a replay returns the same link");
    let (status, list) = status_of(&client, "GET", &links, "trace-read", None, None).await;
    assert_eq!(status, Status::Ok);
    let list: serde_json::Value = serde_json::from_str(&list).unwrap();
    assert_eq!(
        list.as_array().unwrap().len(),
        1,
        "the replay created no duplicate"
    );
    // The same key with a different payload is a conflict.
    let other = serde_json::json!({
        "source_version_id": 2, "target_version_id": 1, "link_type": "RELATES_TO"
    });
    let (status, _) = status_of(
        &client,
        "POST",
        &links,
        "trace-write",
        Some(other),
        Some("k1"),
    )
    .await;
    assert_eq!(status, Status::Conflict);

    // Link delete: scope gate, and a link id of another project is a 404.
    let own = first["id"].as_i64().unwrap();
    let (status, _) = status_of(
        &client,
        "DELETE",
        &format!("{links}/{own}"),
        "trace-read",
        None,
        None,
    )
    .await;
    assert_eq!(status, Status::Forbidden);
    let (status, _) = status_of(
        &client,
        "DELETE",
        &format!("{links}/500"),
        "trace-write",
        None,
        None,
    )
    .await;
    assert_eq!(status, Status::NotFound);
    let (status, body) = status_of(
        &client,
        "DELETE",
        &format!("{links}/{own}"),
        "trace-write",
        None,
        None,
    )
    .await;
    assert_eq!(status, Status::Ok, "{body}");
}

async fn catalog_workflow(client: &Client, conn: &mut PgConnection) {
    use marreq_core::api::{applicability, categories};
    use marreq_core::repository::{CacheRepository, DieselRepo};
    use std::sync::{Arc, RwLock};

    // Give the second Rocket instance its own cache and lock. Both
    // applications use the same test database through separate connections.
    let second_state = AppState {
        repo: Arc::new(RwLock::new(CacheRepository::new(
            DieselRepo::new().unwrap(),
            60,
        ))),
    };
    let second_app = Arc::new(
        Client::tracked(rocket::build().manage(second_state).mount(
            "/api",
            rocket::routes![
                categories::create_by_project,
                applicability::create_by_project
            ],
        ))
        .await
        .unwrap(),
    );
    let writer = "catalog-write";
    let key = Some("catalog-persisted-key-475");
    let payload =
        json!({"title":"Catalog entry", "description":"  Original description  ", "tag":"ENTRY"});
    let patch = json!({"title":"Renamed", "tag":"REVISED"});
    let catalog_path = format!("{RES_BASE}/catalog");
    let (status, before) = status_of(client, "GET", &catalog_path, writer, None, None).await;
    assert_eq!(status, Status::Ok);
    let before: Value = serde_json::from_str(&before).unwrap();

    let mut ids = Vec::new();
    for collection in ["categories", "applicability"] {
        let path = format!("{RES_BASE}/{collection}");
        let other_project = format!("/api/projects/2/{collection}");
        for (request_path, token, expected) in [
            (path.as_str(), "req-write", Status::Forbidden),
            (path.as_str(), "catalog-author", Status::Forbidden),
            (other_project.as_str(), writer, Status::Forbidden),
            (
                other_project.as_str(),
                "catalog-project-a",
                Status::Forbidden,
            ),
        ] {
            let (status, body) = status_of(
                client,
                "POST",
                request_path,
                token,
                Some(payload.clone()),
                key,
            )
            .await;
            assert_eq!(status, expected, "{request_path} / {token}: {body}");
        }

        // Two separate application states exercise PostgreSQL's unique key.
        let retry = rocket::tokio::spawn({
            let second_app = second_app.clone();
            let path = path.clone();
            let payload = payload.clone();
            async move { status_of(&second_app, "POST", &path, writer, Some(payload), key).await }
        });
        let first = status_of(client, "POST", &path, writer, Some(payload.clone()), key).await;
        let retry = retry.await.unwrap();
        assert_eq!(first.0, Status::Created, "{}", first.1);
        assert_eq!(retry, first);
        let id = serde_json::from_str::<Value>(&first.1).unwrap()["id"]
            .as_i64()
            .unwrap();
        ids.push(id);
        assert_eq!(
            status_of(client, "POST", &path, writer, Some(payload.clone()), key).await,
            first
        );
        assert_eq!(
            status_of(
                client,
                "POST",
                &path,
                writer,
                Some(json!({"title":"Different", "description":"Other", "tag":"OTHER"})),
                key
            )
            .await
            .0,
            Status::Conflict
        );
        assert_eq!(
            status_of(
                client,
                "POST",
                &path,
                writer,
                Some(payload.clone()),
                Some("other-create-key")
            )
            .await
            .0,
            Status::Conflict,
            "project tags are unique"
        );
        assert_eq!(
            status_of(client, "POST", &path, writer, Some(payload.clone()), None)
                .await
                .0,
            Status::BadRequest
        );
        for invalid in [
            json!({"title":" ", "description":"Description", "tag":"BAD"}),
            json!({"title":"Title", "description":"Description", "tag":"invalid tag"}),
            json!({"title":"Title", "description":"x".repeat(501), "tag":"BAD"}),
        ] {
            assert_eq!(
                status_of(
                    client,
                    "POST",
                    &path,
                    writer,
                    Some(invalid),
                    Some("invalid-create")
                )
                .await
                .0,
                Status::BadRequest
            );
        }

        let foreign = format!("{path}/2");
        let absent = format!("{path}/9999");
        let foreign_result =
            status_of(client, "PATCH", &foreign, writer, Some(patch.clone()), None).await;
        assert_eq!(foreign_result.0, Status::NotFound);
        assert_eq!(
            status_of(client, "PATCH", &absent, writer, Some(patch.clone()), None).await,
            foreign_result
        );
        assert_eq!(
            status_of(
                client,
                "PATCH",
                &format!("{path}/{id}"),
                "catalog-author",
                Some(patch.clone()),
                None
            )
            .await
            .0,
            Status::Forbidden
        );
    }

    let (status, visible) = status_of(client, "GET", &catalog_path, writer, None, None).await;
    assert_eq!(status, Status::Ok);
    let visible: Value = serde_json::from_str(&visible).unwrap();
    let [category, applicability] = ids[..] else {
        panic!("both catalog entries created")
    };
    for (collection, id) in [("categories", category), ("applicability", applicability)] {
        assert_eq!(
            visible[collection].as_array().unwrap().len(),
            before[collection].as_array().unwrap().len() + 1
        );
        assert!(
            visible[collection]
                .as_array()
                .unwrap()
                .iter()
                .any(|entry| entry["id"] == id && entry["tag"] == "ENTRY")
        );
    }

    let (status, requirement) = status_of(
        client,
        "POST",
        &format!("{RES_BASE}/requirements"),
        writer,
        Some(json!({
            "title":"Catalog workflow requirement", "description":"Use both catalog identifiers",
            "reference_code":"CAT-475", "project_id":1, "author_id":1, "reviewer_id":1,
            "status_id":1, "verification_method_ids":[1], "category_id":category, "applicability_id":applicability
        })),
        Some("catalog-requirement-475"),
    )
    .await;
    assert_eq!(status, Status::Ok, "{requirement}");
    let requirement = serde_json::from_str::<Value>(&requirement).unwrap()["id"]
        .as_i64()
        .unwrap();
    let requirement_path = format!("{RES_BASE}/requirements/{requirement}");
    let versions_path = format!("{requirement_path}/versions");
    let (status, versions) = status_of(client, "GET", &versions_path, writer, None, None).await;
    assert_eq!(status, Status::Ok);
    let version = serde_json::from_str::<Value>(&versions).unwrap()[0]["id"]
        .as_i64()
        .unwrap();
    let approval_path = format!("{versions_path}/{version}/approval");
    for approval in ["reviewed", "approved"] {
        let (status, body) = status_of(
            client,
            "PUT",
            &approval_path,
            writer,
            Some(json!({"state":approval})),
            None,
        )
        .await;
        assert_eq!(status, Status::Ok, "{body}");
    }
    let (status, history) = status_of(client, "GET", &versions_path, writer, None, None).await;
    assert_eq!(status, Status::Ok);
    assert_eq!(
        serde_json::from_str::<Value>(&history).unwrap()[0]["approval_state"],
        "approved"
    );
    let (status, baseline) = status_of(
        client,
        "POST",
        &format!("{RES_BASE}/baselines"),
        writer,
        Some(
            json!({"name":"Catalog workflow baseline", "description":"Preserve captured version"}),
        ),
        Some("catalog-baseline-475"),
    )
    .await;
    assert_eq!(status, Status::Ok, "{baseline}");
    let baseline = serde_json::from_str::<Value>(&baseline).unwrap()["id"]
        .as_i64()
        .unwrap();
    let snapshot_path = format!("{RES_BASE}/baselines/{baseline}/requirements");
    let (snapshot_status, snapshot) =
        status_of(client, "GET", &snapshot_path, writer, None, None).await;
    assert_eq!(snapshot_status, Status::Ok);

    for (collection, id) in [("categories", category), ("applicability", applicability)] {
        let path = format!("{RES_BASE}/{collection}/{id}");
        let (status, result) =
            status_of(client, "PATCH", &path, writer, Some(patch.clone()), None).await;
        assert_eq!(status, Status::Ok, "{result}");
        assert_eq!(
            serde_json::from_str::<Value>(&result).unwrap(),
            json!({
                "project_id":1, "id":id, "tag":"REVISED", "title":"Renamed", "description":"Original description"
            })
        );
        assert_eq!(
            status_of(client, "PATCH", &path, writer, Some(patch.clone()), None).await,
            (status, result)
        );
        assert_eq!(
            status_of(client, "PATCH", &path, writer, Some(json!({})), None)
                .await
                .0,
            Status::BadRequest
        );
        assert_eq!(
            status_of(
                client,
                "PATCH",
                &path,
                writer,
                Some(json!({"project_id":2, "tag":"MOVED"})),
                None
            )
            .await
            .0,
            Status::UnprocessableEntity
        );
    }
    assert_eq!(
        status_of(client, "GET", &versions_path, writer, None, None).await,
        (Status::Ok, history)
    );
    let approved_edit = json!({
        "title":"Updated requirement", "expected_version_id":version,
        "expected_approval_state":"approved"
    });
    let mut stale_approval = approved_edit.clone();
    stale_approval["expected_approval_state"] = json!("draft");
    assert_eq!(
        status_of(
            client,
            "PATCH",
            &requirement_path,
            writer,
            Some(stale_approval),
            None
        )
        .await
        .0,
        Status::Conflict
    );
    let (status, updated) = status_of(
        client,
        "PATCH",
        &requirement_path,
        writer,
        Some(approved_edit),
        None,
    )
    .await;
    assert_eq!(status, Status::Ok, "{updated}");
    let updated = serde_json::from_str::<Value>(&updated).unwrap();
    assert_eq!(updated["requirement"]["approval_state"], "draft");
    assert_ne!(updated["requirement"]["current_version_id"], version);
    let (status, current_snapshot) =
        status_of(client, "GET", &snapshot_path, writer, None, None).await;
    assert_eq!(status, Status::Ok);
    let mut expected = serde_json::from_str::<Vec<Value>>(&snapshot).unwrap();
    // The catalog edits leave the captured row intact. The requirement PATCH
    // moves the live pointer, which changes the baseline's dynamic comparison.
    let captured = expected
        .iter_mut()
        .find(|row| row["id"] == requirement)
        .unwrap();
    assert_eq!(captured["category_id"], category);
    assert_eq!(captured["applicability_id"], applicability);
    assert_eq!(captured["approval_state"], "approved");
    assert_eq!(captured["same_as_current"], true);
    captured["same_as_current"] = json!(false);
    assert_eq!(
        serde_json::from_str::<Vec<Value>>(&current_snapshot).unwrap(),
        expected
    );

    #[derive(QueryableByName)]
    struct AuditEvent {
        #[diesel(sql_type = Text)]
        action_type: String,
        #[diesel(sql_type = diesel::sql_types::Nullable<Text>)]
        old_values: Option<String>,
        #[diesel(sql_type = diesel::sql_types::Nullable<Text>)]
        new_values: Option<String>,
    }
    let requirement_update = diesel::sql_query(
        "SELECT action_type,old_values,new_values FROM logs WHERE project_id=1 AND user_id=1 AND entity_type='REQUIREMENT' AND entity_id=$1 AND action_type='UPDATE'",
    )
    .bind::<Integer, _>(requirement as i32)
    .get_result::<AuditEvent>(conn)
    .unwrap();
    let previous: Value =
        serde_json::from_str(requirement_update.old_values.as_deref().unwrap()).unwrap();
    let updated: Value =
        serde_json::from_str(requirement_update.new_values.as_deref().unwrap()).unwrap();
    assert_eq!(previous["title"], "Catalog workflow requirement");
    assert_eq!(previous["approval_state"], "approved");
    assert_eq!(updated["title"], "Updated requirement");
    assert_eq!(updated["approval_state"], "draft");

    for (entity, id) in [("CATEGORY", category), ("APPLICABILITY", applicability)] {
        let events = diesel::sql_query(
            "SELECT action_type,old_values,new_values FROM logs WHERE project_id=1 AND user_id=1 AND entity_type=$1 AND entity_id=$2 ORDER BY log_id",
        )
        .bind::<Text, _>(entity)
        .bind::<Integer, _>(id as i32)
        .load::<AuditEvent>(conn)
        .unwrap();
        assert_eq!(
            events
                .iter()
                .map(|event| event.action_type.as_str())
                .collect::<Vec<_>>(),
            ["CREATE", "UPDATE"]
        );
        let previous: Value =
            serde_json::from_str(events[1].old_values.as_deref().unwrap()).unwrap();
        let updated: Value =
            serde_json::from_str(events[1].new_values.as_deref().unwrap()).unwrap();
        assert_eq!(previous["title"], "Catalog entry");
        assert_eq!(updated["title"], "Renamed");
    }

    // One OAuth grant can configure both projects when the user has permission
    // in both. The same key gets an independent result in each project.
    for project in [1, 2] {
        let (status, body) = status_of(
            client,
            "POST",
            &format!("/api/projects/{project}/categories"),
            "catalog-dual",
            Some(json!({"title":"Separate projects", "description":"Same key", "tag":"DUAL"})),
            key,
        )
        .await;
        assert_eq!(status, Status::Created, "{body}");
    }
    // A project-scoped personal token works in its project without OAuth
    // consent. A different project still requires a different token scope.
    let path = format!("{RES_BASE}/categories/{category}");
    assert_eq!(
        status_of(
            client,
            "PATCH",
            &path,
            "catalog-project-a",
            Some(patch.clone()),
            None
        )
        .await
        .0,
        Status::Ok
    );
    let state = client.rocket().state::<AppState>().unwrap();
    state
        .repo_write()
        .update_project_member_role(1, 3, 3)
        .unwrap();
    assert_eq!(
        status_of(
            client,
            "POST",
            &format!("{RES_BASE}/categories"),
            "catalog-dual",
            Some(json!({"title":"Separate projects", "description":"Same key", "tag":"DUAL"})),
            key
        )
        .await
        .0,
        Status::Forbidden,
        "revocation must apply even when a replay exists"
    );
}
