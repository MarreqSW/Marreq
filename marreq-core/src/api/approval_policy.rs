// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Marreq

//! Who may approve in a project (`/projects/<id>/approval-policy`).

use crate::api::prelude::*;
use crate::auth::guards::{ProjectConfigurationWrite, ProjectProjectsRead};
use crate::models::{ActionType, EntityType, NewLog};
use crate::repository::{ApprovalPolicy, ApprovalPolicyRepository, LogRepository};

#[get("/projects/<project_id>/approval-policy")]
pub fn get(
    access: ProjectProjectsRead,
    project_id: i32,
    state: &State<AppState>,
) -> ApiResult<Json<ApprovalPolicy>> {
    require_project_permission(
        state,
        access.user(),
        project_id,
        Permission::ViewRequirements,
    )?;
    Ok(Json(state.repo_read().get_approval_policy(project_id)?))
}

/// Recorded in the activity log: whoever can change the rule could also turn
/// it off, approve and turn it on again.
#[put("/projects/<project_id>/approval-policy", data = "<payload>")]
pub fn put(
    access: ProjectConfigurationWrite,
    project_id: i32,
    state: &State<AppState>,
    payload: Json<ApprovalPolicy>,
) -> ApiResult<Json<ApprovalPolicy>> {
    let actor = access.user();
    require_project_permission(
        state,
        actor,
        project_id,
        Permission::ManageProjectConfiguration,
    )?;
    let policy = payload.into_inner();
    let before = state.repo_read().get_approval_policy(project_id)?;
    if policy == before {
        return Ok(Json(policy));
    }
    state
        .repo_write()
        .save_approval_policy(project_id, policy, actor.id)?;
    let log = NewLog {
        user_id: actor.id,
        action_type: ActionType::Update.to_string(),
        entity_type: EntityType::Project.to_string(),
        entity_id: Some(project_id),
        project_id: Some(project_id),
        old_values: serde_json::to_string(&before).ok(),
        new_values: serde_json::to_string(&policy).ok(),
        description: Some(if policy.author_cannot_approve {
            "Approval rule: authors cannot approve their own versions".into()
        } else {
            "Approval rule: authors can approve their own versions".into()
        }),
        ip_address: None,
        user_agent: None,
    };
    if let Err(error) = state.repo_write().insert_log(&log) {
        eprintln!("audit: failed to log the approval rule of project {project_id}: {error:?}");
    }
    Ok(Json(policy))
}
