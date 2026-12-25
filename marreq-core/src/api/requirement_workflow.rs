// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Marreq

//! Requirement workflow configuration (`/projects/<id>/requirement-workflow`).

use crate::api::prelude::*;
use crate::auth::guards::{ProjectConfigurationWrite, ProjectRequirementsRead};
use crate::requirement_workflow::{self as model, RequirementWorkflow};
use crate::services::requirement_workflow_service::{RequirementWorkflowService, WorkflowDocument};

/// The project's workflow: states, transitions and validation issues.
#[get("/projects/<project_id>/requirement-workflow")]
pub fn get(
    access: ProjectRequirementsRead,
    project_id: i32,
    state: &State<AppState>,
) -> ApiResult<Json<WorkflowDocument>> {
    Ok(Json(
        RequirementWorkflowService::new(state.inner()).get(access.user(), project_id)?,
    ))
}

/// The default workflow laid over the project's statuses. Nothing is stored.
#[get("/projects/<project_id>/requirement-workflow/template")]
pub fn template(
    access: ProjectRequirementsRead,
    project_id: i32,
    state: &State<AppState>,
) -> ApiResult<Json<WorkflowDocument>> {
    Ok(Json(
        RequirementWorkflowService::new(state.inner()).template(access.user(), project_id)?,
    ))
}

/// Check a workflow document without saving it.
#[post(
    "/projects/<project_id>/requirement-workflow/validate",
    data = "<payload>"
)]
pub fn validate(
    access: ProjectRequirementsRead,
    project_id: i32,
    state: &State<AppState>,
    payload: Json<RequirementWorkflow>,
) -> ApiResult<Json<Value>> {
    require_project_permission(
        state,
        access.user(),
        project_id,
        Permission::ViewRequirements,
    )?;
    let issues = model::validate(&payload);
    Ok(Json(json!({
        "can_save": model::can_save(&issues, payload.enabled),
        "can_enable": model::can_save(&issues, true),
        "issues": issues,
    })))
}

/// Replace the project's workflow. Statuses missing from the document are
/// deleted when no requirement version uses them.
#[put("/projects/<project_id>/requirement-workflow", data = "<payload>")]
pub fn put(
    access: ProjectConfigurationWrite,
    project_id: i32,
    state: &State<AppState>,
    payload: Json<RequirementWorkflow>,
) -> ApiResult<Json<WorkflowDocument>> {
    Ok(Json(RequirementWorkflowService::new(state.inner()).save(
        access.user(),
        project_id,
        payload.into_inner(),
    )?))
}
