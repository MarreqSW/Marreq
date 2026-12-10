// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Marreq

//! Requirement discussions and shared comment mutation handlers.

use rocket::serde::{Deserialize, Serialize};

use crate::api::prelude::*;
use crate::auth::guards::{
    ApiUserOrBearer, ProjectRequirementsRead, ProjectRequirementsWrite, ProjectUseCasesRead,
    ProjectUseCasesWrite,
};
use crate::config;
use crate::models::{EntityType, NewLog, RequirementComment, User};
use crate::repository::discussions::*;
use crate::repository::{LogRepository, RequirementsRepository, UseCasesRepository};
use crate::services::{CommentService, RequirementService, UserService};

/// Comment reads and receipt replay must reflect membership changes across
/// application instances, independent of the shared cache's expiry.
pub(super) fn require_discussion_permission(
    state: &AppState,
    user: &User,
    project_id: i32,
    permission: Permission,
) -> ApiResult<()> {
    use crate::repository::UserRepository;
    let repo = state.try_repo_read()?;
    let repo = repo.inner_repo();
    let user = repo.get_user_by_id(user.id)?;
    crate::authorization::require_project_permission(repo, &user, project_id, permission)?;
    Ok(())
}

#[derive(Debug, Deserialize, Serialize)]
pub(super) struct CommentReceipt {
    pub id: i32,
}

pub(super) struct CommentAccess {
    actor_id: i32,
    can_write: bool,
    can_moderate: bool,
}

impl CommentAccess {
    pub fn new(
        state: &AppState,
        actor: &User,
        project_id: i32,
        auth: Option<&ApiUserOrBearer>,
        kind: DiscussionKind,
    ) -> Self {
        use crate::permissions::has_permission;
        let repo = state.repo_read();
        let scoped = auth
            .and_then(ApiUserOrBearer::delegated_scopes)
            .is_none_or(|scopes| scopes.iter().any(|scope| scope == kind.scope(true)));
        let can_write =
            scoped && has_permission(&*repo, actor, project_id, Permission::EditRequirements);
        Self {
            actor_id: actor.id,
            can_write,
            can_moderate: can_write
                && has_permission(&*repo, actor, project_id, Permission::ModerateComments),
        }
    }

    pub fn actions(
        &self,
        state: &AppState,
        kind: DiscussionKind,
        parent_id: i32,
        version_id: Option<i32>,
        author_id: i32,
    ) -> (bool, bool) {
        if !self.can_write || (self.actor_id != author_id && !self.can_moderate) {
            return (false, false);
        }
        if let Some(version_id) = version_id {
            let repo = state.repo_read();
            let approval = match kind {
                DiscussionKind::Requirement => repo
                    .get_requirement_version_by_id(version_id)
                    .ok()
                    .filter(|v| v.requirement_id == parent_id)
                    .map(|v| v.approval_state),
                DiscussionKind::UseCase => repo
                    .get_use_case_version(version_id)
                    .ok()
                    .filter(|v| v.use_case_id == parent_id)
                    .map(|v| v.approval_state),
            };
            if approval.is_none_or(|status| {
                config::lock_approved_version_comments() && status.eq_ignore_ascii_case("approved")
            }) {
                return (false, false);
            }
        }
        (self.actor_id == author_id, true)
    }
}

/// Comment as returned by API (includes author display name).
#[derive(Debug, Serialize, Deserialize)]
#[serde(crate = "rocket::serde", rename_all = "snake_case")]
pub struct CommentResponse {
    pub id: i32,
    pub requirement_id: i32,
    pub requirement_version_id: Option<i32>,
    pub author_id: i32,
    pub author_name: String,
    pub body: String,
    pub created_at: chrono::NaiveDateTime,
    pub revision: i32,
    pub updated_at: Option<chrono::NaiveDateTime>,
    pub can_edit: bool,
    pub can_delete: bool,
}

#[get("/projects/<project_id>/requirements/<requirement_id>/comments?<version_id>")]
pub async fn list_by_project(
    access: ProjectRequirementsRead,
    project_id: i32,
    requirement_id: i32,
    version_id: Option<i32>,
    state: &State<AppState>,
) -> ApiResult<Json<Vec<CommentResponse>>> {
    require_discussion_permission(
        state,
        access.user(),
        project_id,
        Permission::ViewRequirements,
    )?;
    let requirement = RequirementService::new(state.inner()).get_by_id(requirement_id)?;
    if requirement.project_id != project_id {
        return Err(ApiError::NotFound("requirement not in project".into()));
    }
    let comments = CommentService::new(state.inner()).list_comments(requirement_id, version_id)?;
    let users = UserService::new(state.inner());
    let actions = CommentAccess::new(
        state,
        access.user(),
        project_id,
        Some(access.auth()),
        DiscussionKind::Requirement,
    );
    Ok(Json(
        comments
            .iter()
            .map(|c| {
                comment_to_response(
                    c,
                    users.get_by_id(c.author_id).ok().map(|u| u.name),
                    actions.actions(
                        state,
                        DiscussionKind::Requirement,
                        requirement_id,
                        c.requirement_version_id,
                        c.author_id,
                    ),
                )
            })
            .collect(),
    ))
}

fn comment_to_response(
    c: &RequirementComment,
    author_name: Option<String>,
    (can_edit, can_delete): (bool, bool),
) -> CommentResponse {
    CommentResponse {
        id: c.id,
        requirement_id: c.requirement_id,
        requirement_version_id: c.requirement_version_id,
        author_id: c.author_id,
        author_name: author_name.unwrap_or_else(|| format!("User#{}", c.author_id)),
        body: c.body.clone(),
        created_at: c.created_at,
        revision: c.revision.unwrap_or(1),
        updated_at: c.updated_at,
        can_edit,
        can_delete,
    }
}

#[post(
    "/projects/<project_id>/requirements/<requirement_id>/comments",
    data = "<payload>"
)]
pub async fn create_by_project(
    access: ProjectRequirementsWrite,
    project_id: i32,
    requirement_id: i32,
    state: &State<AppState>,
    payload: Json<CreateCommentRequest>,
    idempotency_key: crate::api::idempotency::OptionalIdempotencyKey,
) -> ApiResult<(Status, Json<CommentResponse>)> {
    require_discussion_permission(
        state,
        access.user(),
        project_id,
        Permission::EditRequirements,
    )?;
    let requirement = RequirementService::new(state.inner()).get_by_id(requirement_id)?;
    if requirement.project_id != project_id {
        return Err(ApiError::NotFound("requirement not in project".into()));
    }
    if let Some(version_id) = payload.requirement_version_id {
        let version = RequirementService::new(state.inner()).get_version_by_id(version_id)?;
        if version.requirement_id != requirement_id {
            return Err(ApiError::NotFound(
                "version does not belong to requirement".into(),
            ));
        }
        if config::lock_approved_version_comments()
            && version.approval_state.eq_ignore_ascii_case("approved")
        {
            return Err(ApiError::Forbidden(
                "approved versions cannot receive new comments when locked".into(),
            ));
        }
    }
    let principal = access.auth().idempotency_principal();
    let target = format!("project:{project_id}:requirement:{requirement_id}");
    let operation_identity = crate::api::idempotency::operation_identity(
        access.user().id,
        &principal,
        &target,
        "create_requirement_comment",
        &idempotency_key,
    );
    let actions = CommentAccess::new(
        state,
        access.user(),
        project_id,
        Some(access.auth()),
        DiscussionKind::Requirement,
    );
    if let Some(response) = crate::api::idempotency::claim(
        state,
        access.user().id,
        &principal,
        &target,
        "create_requirement_comment",
        &idempotency_key,
        &*payload,
    )? {
        let receipt: CommentReceipt = serde_json::from_value(response)
            .map_err(|_| ApiError::Internal("invalid stored idempotency response".into()))?;
        let comment = CommentService::new(state.inner())
            .list_comments(requirement_id, payload.requirement_version_id)?
            .into_iter()
            .find(|c| {
                c.id == receipt.id
                    && c.author_id == access.user().id
                    && c.requirement_version_id == payload.requirement_version_id
            })
            .ok_or_else(|| ApiError::NotFound("comment is no longer available".into()))?;
        let name = UserService::new(state.inner())
            .get_by_id(comment.author_id)
            .ok()
            .map(|u| u.name);
        return Ok((
            Status::Created,
            Json(comment_to_response(
                &comment,
                name,
                actions.actions(
                    state,
                    DiscussionKind::Requirement,
                    requirement_id,
                    comment.requirement_version_id,
                    comment.author_id,
                ),
            )),
        ));
    }
    let comment = crate::api::idempotency::release_on_repo_error(
        CommentService::new(state.inner()).create_comment_with_idempotency(
            access.user(),
            requirement_id,
            payload.requirement_version_id,
            payload.body.clone(),
            operation_identity,
        ),
        state,
        access.user().id,
        &principal,
        &target,
        "create_requirement_comment",
        &idempotency_key,
    )?;
    let author = UserService::new(state.inner())
        .get_by_id(comment.author_id)
        .ok()
        .map(|u| u.name);
    let response = comment_to_response(
        &comment,
        author,
        actions.actions(
            state,
            DiscussionKind::Requirement,
            requirement_id,
            comment.requirement_version_id,
            comment.author_id,
        ),
    );
    let stored = json!({"id": comment.id});
    crate::api::idempotency::complete(
        state,
        access.user().id,
        &access.auth().idempotency_principal(),
        &format!("project:{project_id}:requirement:{requirement_id}"),
        "create_requirement_comment",
        &idempotency_key,
        &stored,
    )?;
    Ok((Status::Created, Json(response)))
}

#[derive(Debug, rocket::serde::Deserialize, rocket::serde::Serialize)]
#[serde(crate = "rocket::serde", rename_all = "snake_case")]
pub struct CreateCommentRequest {
    pub body: String,
    pub requirement_version_id: Option<i32>,
}

/// List comments for a requirement, optionally filtered by version. Chronological order.
#[get("/requirements/<requirement_id>/comments?<version_id>")]
pub async fn list(
    _user: ApiUser,
    requirement_id: i32,
    version_id: Option<i32>,
    state: &State<AppState>,
) -> ApiResult<Json<Vec<CommentResponse>>> {
    let requirement = RequirementService::new(state.inner()).get_by_id(requirement_id)?;
    let u = _user.user();
    require_discussion_permission(
        state,
        u,
        requirement.project_id,
        Permission::ViewRequirements,
    )?;
    let comments = CommentService::new(state.inner()).list_comments(requirement_id, version_id)?;
    let user_service = UserService::new(state.inner());
    let actions = CommentAccess::new(
        state,
        u,
        requirement.project_id,
        None,
        DiscussionKind::Requirement,
    );
    let responses: Vec<CommentResponse> = comments
        .iter()
        .map(|c| {
            let name = user_service.get_by_id(c.author_id).ok().map(|u| u.name);
            comment_to_response(
                c,
                name,
                actions.actions(
                    state,
                    DiscussionKind::Requirement,
                    requirement_id,
                    c.requirement_version_id,
                    c.author_id,
                ),
            )
        })
        .collect();
    Ok(Json(responses))
}

/// Create a comment. When LOCK_APPROVED_VERSION_COMMENTS is true, returns 403 if
/// requirement_version_id refers to an approved version.
#[post("/requirements/<requirement_id>/comments", data = "<payload>")]
pub async fn create(
    user: ApiUser,
    requirement_id: i32,
    state: &State<AppState>,
    payload: Json<CreateCommentRequest>,
) -> ApiResult<(Status, Json<CommentResponse>)> {
    let requirement = RequirementService::new(state.inner()).get_by_id(requirement_id)?;
    let u = user.user();
    require_discussion_permission(
        state,
        u,
        requirement.project_id,
        Permission::EditRequirements,
    )?;
    if let Some(version_id) = payload.requirement_version_id {
        let version = RequirementService::new(state.inner())
            .get_version_by_id(version_id)
            .map_err(ApiError::from)?;
        if version.requirement_id != requirement_id {
            return Err(ApiError::NotFound(
                "version does not belong to requirement".into(),
            ));
        }
        if config::lock_approved_version_comments()
            && version.approval_state.eq_ignore_ascii_case("approved")
        {
            return Err(ApiError::Forbidden(
                "approved versions cannot receive new comments when locked".into(),
            ));
        }
    }
    let comment = CommentService::new(state.inner()).create_comment(
        u,
        requirement_id,
        payload.requirement_version_id,
        payload.body.clone(),
    )?;
    let author_name = UserService::new(state.inner())
        .get_by_id(comment.author_id)
        .ok()
        .map(|u| u.name);
    let response = comment_to_response(&comment, author_name, (true, true));

    let new_log = NewLog {
        user_id: u.id,
        action_type: "CREATE".to_string(),
        entity_type: EntityType::Comment.to_string(),
        entity_id: Some(comment.id),
        project_id: Some(requirement.project_id),
        old_values: None,
        new_values: None,
        description: Some(format!(
            "Comment on requirement {} (version {:?})",
            requirement_id, payload.requirement_version_id
        )),
        ip_address: user.log_ctx().ip_address().map(str::to_string),
        user_agent: user.log_ctx().user_agent().map(str::to_string),
    };
    let _ = state.repo_write().insert_log(&new_log);

    Ok((Status::Created, Json(response)))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EditCommentRequest {
    pub expected_revision: i32,
    pub body: String,
}

#[patch(
    "/projects/<project_id>/requirements/<parent_id>/comments/<comment_id>",
    data = "<body>"
)]
pub fn edit_requirement(
    access: ProjectRequirementsWrite,
    project_id: i32,
    parent_id: i32,
    comment_id: i32,
    body: Json<EditCommentRequest>,
    state: &State<AppState>,
) -> ApiResult<Json<CommentMutation>> {
    let target = DiscussionTarget {
        kind: DiscussionKind::Requirement,
        project_id,
        parent_id,
        comment_id,
    };
    let actor = DiscussionActor::from(access.auth());
    let service = CommentService::new(state);
    Ok(Json(service.mutate(
        &actor,
        target,
        body.expected_revision,
        CommentChange::Edit(&body.body),
    )?))
}

#[delete(
    "/projects/<project_id>/requirements/<parent_id>/comments/<comment_id>?<expected_revision>"
)]
pub fn delete_requirement(
    access: ProjectRequirementsWrite,
    project_id: i32,
    parent_id: i32,
    comment_id: i32,
    expected_revision: i32,
    state: &State<AppState>,
) -> ApiResult<Status> {
    let target = DiscussionTarget {
        kind: DiscussionKind::Requirement,
        project_id,
        parent_id,
        comment_id,
    };
    let actor = DiscussionActor::from(access.auth());
    let service = CommentService::new(state);
    service.mutate(&actor, target, expected_revision, CommentChange::Delete)?;
    Ok(Status::NoContent)
}

#[get("/projects/<project_id>/requirements/<parent_id>/comments/<comment_id>/history")]
pub fn history_requirement(
    access: ProjectRequirementsRead,
    project_id: i32,
    parent_id: i32,
    comment_id: i32,
    state: &State<AppState>,
) -> ApiResult<Json<Vec<CommentRevision>>> {
    let target = DiscussionTarget {
        kind: DiscussionKind::Requirement,
        project_id,
        parent_id,
        comment_id,
    };
    let actor = DiscussionActor::from(access.auth());
    let service = CommentService::new(state);
    Ok(Json(service.history(&actor, target)?))
}

#[patch(
    "/projects/<project_id>/use-cases/<parent_id>/comments/<comment_id>",
    data = "<body>"
)]
pub fn edit_use_case(
    access: ProjectUseCasesWrite,
    project_id: i32,
    parent_id: i32,
    comment_id: i32,
    body: Json<EditCommentRequest>,
    state: &State<AppState>,
) -> ApiResult<Json<CommentMutation>> {
    let target = DiscussionTarget {
        kind: DiscussionKind::UseCase,
        project_id,
        parent_id,
        comment_id,
    };
    let actor = DiscussionActor::from(access.auth());
    let service = CommentService::new(state);
    Ok(Json(service.mutate(
        &actor,
        target,
        body.expected_revision,
        CommentChange::Edit(&body.body),
    )?))
}

#[delete("/projects/<project_id>/use-cases/<parent_id>/comments/<comment_id>?<expected_revision>")]
pub fn delete_use_case(
    access: ProjectUseCasesWrite,
    project_id: i32,
    parent_id: i32,
    comment_id: i32,
    expected_revision: i32,
    state: &State<AppState>,
) -> ApiResult<Status> {
    let target = DiscussionTarget {
        kind: DiscussionKind::UseCase,
        project_id,
        parent_id,
        comment_id,
    };
    let actor = DiscussionActor::from(access.auth());
    let service = CommentService::new(state);
    service.mutate(&actor, target, expected_revision, CommentChange::Delete)?;
    Ok(Status::NoContent)
}

#[get("/projects/<project_id>/use-cases/<parent_id>/comments/<comment_id>/history")]
pub fn history_use_case(
    access: ProjectUseCasesRead,
    project_id: i32,
    parent_id: i32,
    comment_id: i32,
    state: &State<AppState>,
) -> ApiResult<Json<Vec<CommentRevision>>> {
    let target = DiscussionTarget {
        kind: DiscussionKind::UseCase,
        project_id,
        parent_id,
        comment_id,
    };
    let actor = DiscussionActor::from(access.auth());
    let service = CommentService::new(state);
    Ok(Json(service.history(&actor, target)?))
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
    use crate::models::{Project, ProjectMember, Requirement, RequirementComment};
    use crate::repository::{CacheRepository, diesel_repo_mock::DieselRepoMock};
    use crate::status_enums::ProjectStatus;
    use chrono::NaiveDate;
    use rocket::http::{ContentType, Status};
    use rocket::local::asynchronous::Client;
    use std::sync::{Arc, RwLock};

    type TestState = AppState<CacheRepository<DieselRepoMock>>;

    const ADMIN_ID: i32 = 1;
    const PROJECT_ID: i32 = 1;
    const REQ_ID: i32 = 1;

    fn epoch() -> chrono::NaiveDateTime {
        NaiveDate::from_ymd_opt(2020, 1, 1)
            .unwrap()
            .and_hms_opt(0, 0, 0)
            .unwrap()
    }

    fn state_from_repo(repo: DieselRepoMock) -> TestState {
        AppState {
            repo: Arc::new(RwLock::new(CacheRepository::new(repo, 0))),
        }
    }

    async fn client_with_repo(repo: DieselRepoMock) -> Client {
        let rocket = rocket::build()
            .manage(state_from_repo(repo))
            .mount("/api", routes![list, create]);
        Client::tracked(rocket).await.unwrap()
    }

    fn auth_cookie(
        client: &rocket::local::asynchronous::Client,
        user_id: i32,
    ) -> rocket::http::Cookie<'static> {
        auth_cookie_for(client, user_id)
    }

    fn repo_with_requirement_and_member() -> DieselRepoMock {
        let mut repo = DieselRepoMock::default().with_admin_user();
        repo.projects.insert(
            PROJECT_ID,
            Project {
                id: PROJECT_ID,
                name: "Test Project".into(),
                description: Some("Desc".into()),
                creation_date: None,
                update_date: None,
                status: ProjectStatus::Active,
                owner_id: Some(ADMIN_ID),
                slug: "test-project".into(),
                group_id: None,
                archived_at: None,
                archived_by: None,
            },
        );
        repo.project_members.push(ProjectMember {
            project_id: PROJECT_ID,
            user_id: ADMIN_ID,
            role: 1,
            created_at: epoch(),
            updated_at: epoch(),
        });
        repo.requirements.insert(
            REQ_ID,
            Requirement {
                id: REQ_ID,
                current_version_id: None,
                same_as_current: None,
                title: "Req".into(),
                description: "Desc".into(),
                status_id: 1,
                author_id: ADMIN_ID,
                reviewer_id: ADMIN_ID,
                reference_code: "R1".into(),
                category_id: 1,
                parent_id: None,
                creation_date: epoch(),
                update_date: epoch(),
                deadline_date: None,
                applicability_id: 1,
                justification: None,
                project_id: PROJECT_ID,
                approval_state: "draft".into(),
                approved_by: None,
                approved_at: None,
                custom_fields: None,
            },
        );
        repo
    }

    #[rocket::async_test]
    async fn list_returns_empty_when_no_comments() {
        let client = client_with_repo(repo_with_requirement_and_member()).await;
        let response = client
            .get(format!("/api/requirements/{}/comments", REQ_ID))
            .private_cookie(auth_cookie(&client, ADMIN_ID))
            .dispatch()
            .await;
        assert_eq!(response.status(), Status::Ok);
        let body: Vec<CommentResponse> = response.into_json().await.unwrap();
        assert!(body.is_empty());
    }

    #[rocket::async_test]
    async fn list_returns_comments_when_present() {
        let mut repo = repo_with_requirement_and_member();
        repo.requirement_comments.push(RequirementComment {
            id: 1,
            requirement_id: REQ_ID,
            requirement_version_id: None,
            author_id: ADMIN_ID,
            body: "A comment".into(),
            created_at: epoch(),
            revision: None,
            updated_at: None,
            deleted_at: None,
        });
        let client = client_with_repo(repo).await;
        let response = client
            .get(format!("/api/requirements/{}/comments", REQ_ID))
            .private_cookie(auth_cookie(&client, ADMIN_ID))
            .dispatch()
            .await;
        assert_eq!(response.status(), Status::Ok);
        let body: Vec<CommentResponse> = response.into_json().await.unwrap();
        assert_eq!(body.len(), 1);
        assert_eq!(body[0].body, "A comment");
        assert_eq!(body[0].requirement_id, REQ_ID);
    }

    #[rocket::async_test]
    async fn list_returns_403_when_not_project_member() {
        let mut repo = repo_with_requirement_and_member();
        repo.users.get_mut(&ADMIN_ID).unwrap().is_admin = false;
        repo.project_members.clear();
        let client = client_with_repo(repo).await;
        let response = client
            .get(format!("/api/requirements/{}/comments", REQ_ID))
            .private_cookie(auth_cookie(&client, ADMIN_ID))
            .dispatch()
            .await;
        assert_eq!(response.status(), Status::Forbidden);
    }

    #[rocket::async_test]
    async fn list_returns_404_when_requirement_missing() {
        let client = client_with_repo(repo_with_requirement_and_member()).await;
        let response = client
            .get("/api/requirements/999/comments")
            .private_cookie(auth_cookie(&client, ADMIN_ID))
            .dispatch()
            .await;
        assert_eq!(response.status(), Status::NotFound);
    }

    #[rocket::async_test]
    async fn create_returns_201_and_comment_body() {
        let client = client_with_repo(repo_with_requirement_and_member()).await;
        let response = client
            .post(format!("/api/requirements/{}/comments", REQ_ID))
            .header(ContentType::JSON)
            .private_cookie(auth_cookie(&client, ADMIN_ID))
            .body(r#"{"body":"New comment"}"#)
            .dispatch()
            .await;
        assert_eq!(response.status(), Status::Created);
        let body: CommentResponse = response.into_json().await.unwrap();
        assert_eq!(body.body, "New comment");
        assert_eq!(body.requirement_id, REQ_ID);
        assert_eq!(body.author_id, ADMIN_ID);
    }

    #[rocket::async_test]
    async fn create_returns_403_when_not_project_member() {
        let mut repo = repo_with_requirement_and_member();
        repo.users.get_mut(&ADMIN_ID).unwrap().is_admin = false;
        repo.project_members.clear();
        let client = client_with_repo(repo).await;
        let response = client
            .post(format!("/api/requirements/{}/comments", REQ_ID))
            .header(ContentType::JSON)
            .private_cookie(auth_cookie(&client, ADMIN_ID))
            .body(r#"{"body":"New comment"}"#)
            .dispatch()
            .await;
        assert_eq!(response.status(), Status::Forbidden);
    }

    #[rocket::async_test]
    async fn create_returns_404_when_requirement_missing() {
        let client = client_with_repo(repo_with_requirement_and_member()).await;
        let response = client
            .post("/api/requirements/999/comments")
            .header(ContentType::JSON)
            .private_cookie(auth_cookie(&client, ADMIN_ID))
            .body(r#"{"body":"New comment"}"#)
            .dispatch()
            .await;
        assert_eq!(response.status(), Status::NotFound);
    }

    #[test]
    fn comment_to_response_uses_author_name_when_available() {
        let c = RequirementComment {
            id: 1,
            requirement_id: REQ_ID,
            requirement_version_id: None,
            author_id: ADMIN_ID,
            body: "Hi".into(),
            created_at: epoch(),
            revision: None,
            updated_at: None,
            deleted_at: None,
        };
        let r = comment_to_response(&c, Some("Alice".into()), (true, true));
        assert_eq!(r.author_name, "Alice");
        assert_eq!(r.body, "Hi");
    }

    #[test]
    fn comment_to_response_falls_back_to_user_id_when_name_missing() {
        let c = RequirementComment {
            id: 1,
            requirement_id: REQ_ID,
            requirement_version_id: None,
            author_id: 42,
            body: "Hi".into(),
            created_at: epoch(),
            revision: None,
            updated_at: None,
            deleted_at: None,
        };
        let r = comment_to_response(&c, None, (false, false));
        assert_eq!(r.author_name, "User#42");
    }
}
