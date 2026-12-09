// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Marreq

//! Request guards for session, API, project, HTML project, and group access.
//!
//! Public guard types are re-exported from this module to keep existing
//! `crate::auth::guards::*` call sites stable while each guard implementation
//! lives in a focused submodule.

mod admin;
mod api;
mod bearer;
mod group;
mod html;
mod project;
mod route_params;
pub(crate) mod session;

pub use admin::AdminOnly;
pub use api::ApiUser;
pub use bearer::{
    ApiUserOrBearer, AuthenticationSource, BaselinesRead, BaselinesWrite, ConfigurationWrite,
    McpAuditAuth, McpPrincipalAuth, ProjectsRead, RequirementsAndBaselinesRead,
    RequirementsAndTraceabilityRead, RequirementsAndVerificationsRead, RequirementsApprove,
    RequirementsRead, RequirementsVerificationsAndTraceabilityRead, RequirementsWrite,
    TraceabilityRead, TraceabilityWrite, UseCasesApprove, UseCasesRead, UseCasesWrite,
    VerificationsAndBaselinesRead, VerificationsRead, VerificationsWrite, request_has_valid_bearer,
};
pub use group::{HtmlGroupAccess, HtmlGroupManageAccess};
pub use html::HtmlProjectAccess;
pub use project::{
    ProjectAccess, ProjectAccessOrBearer, ProjectBaselinesRead, ProjectBaselinesWrite,
    ProjectConfigurationWrite, ProjectProjectsRead, ProjectRequirementsAndBaselinesRead,
    ProjectRequirementsAndTraceabilityRead, ProjectRequirementsAndVerificationsRead,
    ProjectRequirementsApprove, ProjectRequirementsRead,
    ProjectRequirementsVerificationsAndTraceabilityRead, ProjectRequirementsWrite,
    ProjectTraceabilityRead, ProjectTraceabilityWrite, ProjectUseCasesApprove, ProjectUseCasesRead,
    ProjectUseCasesWrite, ProjectVerificationsAndBaselinesRead, ProjectVerificationsRead,
    ProjectVerificationsWrite,
};
pub use session::SessionUser;
