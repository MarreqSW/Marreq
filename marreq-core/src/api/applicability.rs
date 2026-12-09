// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Marreq

use crate::api::prelude::*;
use crate::models::{Applicability, NewApplicability};
use crate::services::ApplicabilityService;

use crate::api::catalog::{catalog_mutation_error, catalog_service, required_catalog_key};
use crate::api::idempotency::OptionalIdempotencyKey;
use crate::auth::guards::ProjectConfigurationWrite;
use crate::models::catalog::{CatalogKind, CreateCatalogEntry, PatchCatalogEntry};

#[post("/projects/<project_id>/applicability", data = "<payload>")]
pub fn create_by_project(
    access: ProjectConfigurationWrite,
    project_id: i32,
    key: OptionalIdempotencyKey,
    state: &State<AppState>,
    payload: Json<CreateCatalogEntry>,
) -> ApiResult<(Status, Value)> {
    let result = catalog_service(state, &access, project_id)
        .create(
            CatalogKind::Applicability,
            &access.idempotency_principal(),
            required_catalog_key(&key)?,
            payload.into_inner(),
        )
        .map_err(catalog_mutation_error)?;
    Ok((Status::Created, result))
}

#[patch("/projects/<project_id>/applicability/<id>", data = "<payload>")]
pub fn patch_by_project(
    access: ProjectConfigurationWrite,
    project_id: i32,
    state: &State<AppState>,
    id: i32,
    payload: Json<PatchCatalogEntry>,
) -> ApiResult<Json<Value>> {
    catalog_service(state, &access, project_id)
        .patch(CatalogKind::Applicability, id, payload.into_inner())
        .map(Json)
        .map_err(catalog_mutation_error)
}

#[get("/applicability")]
pub async fn list(user: ApiUser, state: &State<AppState>) -> ApiResult<Json<Vec<Applicability>>> {
    let service = ApplicabilityService::new(state.inner());
    let mut items = service.list_all()?;
    let repo = state.repo_read();
    items.retain(|item| {
        crate::permissions::has_permission(
            &*repo,
            user.user(),
            item.project_id,
            Permission::ViewRequirements,
        )
    });
    Ok(Json(items))
}

#[get("/applicability/<id>")]
pub async fn get(
    user: ApiUser,
    state: &State<AppState>,
    id: i32,
) -> ApiResult<Json<Applicability>> {
    let service = ApplicabilityService::new(state.inner());
    let applicability = service.get_by_id(id)?;
    require_project_permission(
        state,
        user.user(),
        applicability.project_id,
        Permission::ViewRequirements,
    )?;

    Ok(Json(applicability))
}

#[post("/applicability", data = "<payload>")]
pub async fn create(
    user: ApiUser,
    state: &State<AppState>,
    payload: Json<NewApplicability>,
) -> ApiResult<(Status, Value)> {
    require_project_permission(
        state,
        user.user(),
        payload.project_id,
        Permission::ManageProjectConfiguration,
    )?;
    let service = ApplicabilityService::new(state.inner());
    let id = service.create(user.user(), payload.into_inner())?;

    Ok((Status::Created, json!({ "status": "ok", "id": id })))
}

#[put("/applicability/<id>", data = "<payload>")]
pub async fn update(
    user: ApiUser,
    state: &State<AppState>,
    id: i32,
    payload: Json<NewApplicability>,
) -> ApiResult<Value> {
    let service = ApplicabilityService::new(state.inner());
    let current = service.get_by_id(id)?;
    require_project_permission(
        state,
        user.user(),
        current.project_id,
        Permission::ManageProjectConfiguration,
    )?;
    let payload = payload.into_inner();
    if payload.project_id != current.project_id {
        return Err(ApiError::UnprocessableEntity(
            "applicability project cannot be changed".into(),
        ));
    }
    service.update(user.user(), id, payload)?;

    Ok(json!({
        "status": "ok",
        "message": "Applicability updated successfully"
    }))
}

#[delete("/applicability/<id>")]
pub async fn delete(user: ApiUser, state: &State<AppState>, id: i32) -> ApiResult<Status> {
    let service = ApplicabilityService::new(state.inner());
    let applicability = service.get_by_id(id)?;
    require_project_permission(
        state,
        user.user(),
        applicability.project_id,
        Permission::ManageProjectConfiguration,
    )?;
    service.delete(user.user(), id)?;
    Ok(Status::NoContent)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::AppState;
    use crate::auth::session::test_session_cookie_for;

    fn auth_cookie_for(
        client: &rocket::local::asynchronous::Client,
        user_id: i32,
    ) -> rocket::http::Cookie<'static> {
        let state = client.rocket().state::<TestState>().unwrap();
        test_session_cookie_for(state, user_id)
    }
    use crate::repository::{CacheRepository, diesel_repo_mock::DieselRepoMock};
    use rocket::http::ContentType;
    use rocket::local::asynchronous::{Client, LocalResponse};
    use serde_json::{Value, json};
    use std::sync::{Arc, RwLock};

    type TestState = AppState<CacheRepository<DieselRepoMock>>;

    const ADMIN_ID: i32 = 1;

    fn test_state() -> TestState {
        let repo = CacheRepository::new(DieselRepoMock::default().with_admin_user(), 0);
        AppState {
            repo: Arc::new(RwLock::new(repo)),
        }
    }

    async fn test_client() -> Client {
        let rocket = rocket::build()
            .manage(test_state())
            .mount("/api", routes![list, get, create, update, delete]);
        Client::tracked(rocket).await.unwrap()
    }

    fn auth_cookie(client: &rocket::local::asynchronous::Client) -> rocket::http::Cookie<'static> {
        auth_cookie_for(client, ADMIN_ID)
    }

    async fn post_with_body<'c>(
        client: &'c Client,
        path: &'c str,
        body: Value,
    ) -> LocalResponse<'c> {
        client
            .post(path)
            .header(ContentType::JSON)
            .private_cookie(auth_cookie(client))
            .body(body.to_string())
            .dispatch()
            .await
    }

    #[rocket::async_test]
    async fn list_returns_empty_array() {
        let client = test_client().await;
        let response = client
            .get("/api/applicability")
            .private_cookie(auth_cookie(&client))
            .dispatch()
            .await;
        assert_eq!(response.status(), Status::Ok);
        let items: Vec<Applicability> = response.into_json().await.unwrap();
        assert!(items.is_empty());
    }

    #[rocket::async_test]
    async fn create_returns_created_id() {
        let client = test_client().await;
        let response = post_with_body(
            &client,
            "/api/applicability",
            json!({
                "id": null,
                "title": "Safety",
                "description": "Applies to safety",
                "tag": "safety",
                "project_id": 1
            }),
        )
        .await;

        assert_eq!(response.status(), Status::Created);
        let payload: Value = response.into_json().await.unwrap();
        assert_eq!(payload.get("status"), Some(&Value::from("ok")));
        assert_eq!(payload.get("id"), Some(&Value::from(1)));
    }

    #[rocket::async_test]
    async fn update_changes_existing_applicability() {
        let client = test_client().await;
        let create_response = post_with_body(
            &client,
            "/api/applicability",
            json!({
                "id": null,
                "title": "Legacy",
                "description": "Old description",
                "tag": "legacy",
                "project_id": 2
            }),
        )
        .await;
        let created: Value = create_response.into_json().await.unwrap();
        let id = created.get("id").and_then(Value::as_i64).unwrap() as i32;

        let response = client
            .put(format!("/api/applicability/{id}"))
            .header(ContentType::JSON)
            .private_cookie(auth_cookie(&client))
            .body(
                json!({
                    "id": id,
                    "title": "Modern",
                    "description": "Updated description",
                    "tag": "modern",
                    "project_id": 2
                })
                .to_string(),
            )
            .dispatch()
            .await;

        assert_eq!(response.status(), Status::Ok);
        let message: Value = response.into_json().await.unwrap();
        assert_eq!(
            message.get("message"),
            Some(&Value::from("Applicability updated successfully"))
        );

        let get_response = client
            .get(format!("/api/applicability/{id}"))
            .private_cookie(auth_cookie(&client))
            .dispatch()
            .await;
        let fetched: Applicability = get_response.into_json().await.unwrap();
        assert_eq!(fetched.title, "Modern");
        assert_eq!(fetched.description, "Updated description");
    }

    #[rocket::async_test]
    async fn delete_removes_applicability() {
        let client = test_client().await;
        let create_response = post_with_body(
            &client,
            "/api/applicability",
            json!({
                "id": null,
                "title": "To be removed",
                "description": "Temporary",
                "tag": "temp",
                "project_id": 1
            }),
        )
        .await;
        let created: Value = create_response.into_json().await.unwrap();
        let id = created.get("id").and_then(Value::as_i64).unwrap() as i32;

        let delete_response = client
            .delete(format!("/api/applicability/{id}"))
            .private_cookie(auth_cookie(&client))
            .dispatch()
            .await;
        assert_eq!(delete_response.status(), Status::NoContent);

        let not_found = client
            .get(format!("/api/applicability/{id}"))
            .private_cookie(auth_cookie(&client))
            .dispatch()
            .await;
        assert_eq!(not_found.status(), Status::NotFound);
    }
}
