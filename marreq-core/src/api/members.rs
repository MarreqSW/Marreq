// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Marreq

//! REST API for project members and effective permissions.

use rocket::State;
use rocket::serde::Deserialize;

use crate::api::prelude::*;
use crate::auth::guards::{ProjectAccessOrBearer, ProjectProjectsRead};
use crate::models::{ActionType, EntityType, NewProjectMember, ProjectMember};
use crate::permissions::{
    EffectivePermissions, ROLE_ADMIN, effective_permissions, require_visible_user, role_label,
};
use crate::repository::{
    ProjectMembersRepository, ProjectReviewersRepository, ProjectsRepository, UserRepository,
};
use crate::services::log_change;
use serde_json::{Value, json};
use std::collections::BTreeSet;

/// Response for one project member (id is user_id).
#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub struct MemberResponse {
    pub user_id: i32,
    pub role: i32,
    pub role_label: &'static str,
    pub username: String,
    pub name: String,
}

/// GET /api/projects/<project_id>/me/permissions — effective permissions for the current user.
#[get("/projects/<project_id>/me/permissions")]
pub async fn get_my_permissions(
    access: ProjectProjectsRead,
    project_id: i32,
    state: &State<AppState>,
) -> ApiResult<Json<EffectivePermissions>> {
    let repo = state.repo_read();
    let perms = effective_permissions(&*repo, access.user(), project_id);
    Ok(Json(perms))
}

/// GET /api/projects/<project_id>/members — list project members. Requires ViewRequirements.
#[get("/projects/<project_id>/members")]
pub async fn list_members(
    access: ProjectAccessOrBearer,
    project_id: i32,
    state: &State<AppState>,
) -> ApiResult<Json<Vec<MemberResponse>>> {
    require_project_permission(
        state,
        access.user(),
        project_id,
        Permission::ViewRequirements,
    )?;
    let repo = state.repo_read();
    let _ = repo.get_project_by_id(project_id).map_err(ApiError::from)?;
    let members = repo
        .get_members_by_project(project_id)
        .map_err(ApiError::from)?;
    let out: Vec<MemberResponse> = members
        .into_iter()
        .map(|m| {
            let user = repo.get_user_by_id(m.user_id).ok();
            MemberResponse {
                user_id: m.user_id,
                role: m.role,
                role_label: role_label(m.role),
                username: user
                    .as_ref()
                    .map(|u| u.username.clone())
                    .unwrap_or_default(),
                name: user.as_ref().map(|u| u.name.clone()).unwrap_or_default(),
            }
        })
        .collect();
    Ok(Json(out))
}

#[derive(Debug, Deserialize)]
#[serde(crate = "rocket::serde", rename_all = "snake_case")]
pub struct SetRoleRequest {
    pub role: i32,
}

fn is_last_admin(members: &[ProjectMember], member: &ProjectMember) -> bool {
    member.role == ROLE_ADMIN && members.iter().filter(|m| m.role == ROLE_ADMIN).count() <= 1
}

/// Both sides of a change, with no role while the person is not a member.
fn member_values(user_id: i32, role: Option<i32>) -> Value {
    json!({ "user_id": user_id, "role": role.map(role_label) })
}

fn username<R: UserRepository>(repo: &R, user_id: i32) -> String {
    repo.get_user_by_id(user_id)
        .map(|u| u.username)
        .unwrap_or_else(|_| format!("user {user_id}"))
}

/// PUT /api/projects/<project_id>/members/<user_id> — assign or update role. Requires ManageProjectMembers.
///
/// A project manager can add only people whose account they can already see; any
/// other id answers 404, like one that does not exist. The last Admin keeps the role.
#[put("/projects/<project_id>/members/<user_id>", data = "<body>")]
pub async fn set_member_role(
    access: ProjectAccessOrBearer,
    project_id: i32,
    user_id: i32,
    state: &State<AppState>,
    body: Json<SetRoleRequest>,
) -> ApiResult<Json<MemberResponse>> {
    require_project_permission(
        state,
        access.user(),
        project_id,
        Permission::ManageProjectMembers,
    )?;
    let role = body.into_inner().role;
    if !(1..=4).contains(&role) {
        return Err(ApiError::BadRequest(
            "role must be 1 (Admin), 2 (Reviewer), 3 (Author), or 4 (Viewer)".into(),
        ));
    }
    let actor = access.user();
    let mut repo = state.repo_write();
    let _project = repo.get_project_by_id(project_id).map_err(ApiError::from)?;
    let members = repo.get_members_by_project(project_id)?;
    let before = members.iter().find(|m| m.user_id == user_id);
    match before {
        Some(member) => {
            if role != ROLE_ADMIN && is_last_admin(&members, member) {
                return Err(ApiError::BadRequest(
                    "cannot change the role of the last Admin; assign another Admin first".into(),
                ));
            }
        }
        None => require_visible_user(&*repo, actor, user_id)?,
    }
    let user = repo.get_user_by_id(user_id).map_err(ApiError::from)?;
    let old_role = before.map(|m| m.role);
    repo.add_project_member(&NewProjectMember {
        project_id,
        user_id,
        role,
    })?;
    if old_role != Some(role) {
        let label = role_label(role);
        let description = match old_role {
            Some(old) => format!(
                "Role of '{}' changed from {} to {label}",
                user.username,
                role_label(old)
            ),
            None => format!("'{}' added to the project as {label}", user.username),
        };
        log_change(
            &mut *repo,
            actor,
            ActionType::Update,
            (EntityType::Project, project_id, Some(project_id)),
            description,
            Some(member_values(user_id, old_role)),
            Some(member_values(user_id, Some(role))),
        );
    }
    Ok(Json(MemberResponse {
        user_id,
        role,
        role_label: role_label(role),
        username: user.username,
        name: user.name,
    }))
}

/// DELETE /api/projects/<project_id>/members/<user_id> — remove member. Requires ManageProjectMembers.
#[delete("/projects/<project_id>/members/<user_id>")]
pub async fn remove_member(
    access: ProjectAccessOrBearer,
    project_id: i32,
    user_id: i32,
    state: &State<AppState>,
) -> ApiResult<Status> {
    require_project_permission(
        state,
        access.user(),
        project_id,
        Permission::ManageProjectMembers,
    )?;
    // One lock for the check and the change, so that two requests cannot each
    // remove one of the last two Admins.
    let mut repo = state.repo_write();
    let members = repo.get_members_by_project(project_id)?;
    let Some(member) = members.iter().find(|m| m.user_id == user_id) else {
        return Err(ApiError::NotFound("member not in project".into()));
    };
    if is_last_admin(&members, member) {
        return Err(ApiError::BadRequest(
            "cannot remove the last Admin; assign another Admin first".into(),
        ));
    }
    repo.remove_project_member(project_id, user_id)?;
    let name = username(&*repo, user_id);
    log_change(
        &mut *repo,
        access.user(),
        ActionType::Update,
        (EntityType::Project, project_id, Some(project_id)),
        format!("'{name}' removed from the project"),
        Some(member_values(user_id, Some(member.role))),
        Some(member_values(user_id, None)),
    );
    Ok(Status::NoContent)
}

/// GET /api/projects/<project_id>/reviewers — user ids designated as project reviewers.
#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub struct ProjectReviewersResponse {
    pub user_ids: Vec<i32>,
}

#[get("/projects/<project_id>/reviewers")]
pub async fn list_project_reviewers(
    access: ProjectProjectsRead,
    project_id: i32,
    state: &State<AppState>,
) -> ApiResult<Json<ProjectReviewersResponse>> {
    require_project_permission(
        state,
        access.user(),
        project_id,
        Permission::ViewRequirements,
    )?;
    let repo = state.repo_read();
    let _ = repo.get_project_by_id(project_id).map_err(ApiError::from)?;
    let user_ids = repo
        .list_project_reviewer_ids(project_id)
        .map_err(ApiError::from)?;
    Ok(Json(ProjectReviewersResponse { user_ids }))
}

#[derive(Debug, Deserialize)]
#[serde(crate = "rocket::serde", rename_all = "snake_case")]
pub struct PutProjectReviewersRequest {
    pub user_ids: Vec<i32>,
}

/// PUT /api/projects/<project_id>/reviewers — replace reviewer list (members only). Requires ManageProjectMembers.
#[put("/projects/<project_id>/reviewers", data = "<body>")]
pub async fn put_project_reviewers(
    access: ProjectAccessOrBearer,
    project_id: i32,
    state: &State<AppState>,
    body: Json<PutProjectReviewersRequest>,
) -> ApiResult<Json<ProjectReviewersResponse>> {
    require_project_permission(
        state,
        access.user(),
        project_id,
        Permission::ManageProjectMembers,
    )?;
    let user_ids = body.into_inner().user_ids;
    let mut repo = state.repo_write();
    let before = repo.list_project_reviewer_ids(project_id)?;
    repo.replace_project_reviewers(project_id, &user_ids)?;
    let old: BTreeSet<i32> = before.into_iter().collect();
    let new: BTreeSet<i32> = user_ids.iter().copied().collect();
    if old != new {
        let names: Vec<String> = new.iter().map(|id| username(&*repo, *id)).collect();
        let description = if names.is_empty() {
            "Project reviewers: none".to_string()
        } else {
            format!("Project reviewers: {}", names.join(", "))
        };
        log_change(
            &mut *repo,
            access.user(),
            ActionType::Update,
            (EntityType::Project, project_id, Some(project_id)),
            description,
            Some(json!({ "reviewer_ids": old })),
            Some(json!({ "reviewer_ids": new })),
        );
    }
    Ok(Json(ProjectReviewersResponse { user_ids }))
}
