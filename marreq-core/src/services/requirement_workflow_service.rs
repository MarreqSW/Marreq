// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Marreq

//! Requirement workflow: configuration and enforcement.
//!
//! See [`crate::requirement_workflow`] for the model. This service loads and
//! saves a project's workflow and decides, for an enabled workflow, which
//! state and approval a requirement takes when it is created, edited or moved.
//! A project whose workflow is disabled keeps the legacy behavior; every
//! `plan_*` function then returns `None` and callers apply their usual rules.

use std::collections::HashSet;

use serde::Serialize;

use crate::app::{AppState, DieselCachedRepo};
use crate::authorization::{AUTHOR_CANNOT_APPROVE, is_author_kept_from_approving};
use crate::authorization::{
    AuthorizationError, require_project_permission, require_project_reviewer,
};
use crate::logger::{LogCtx, Logger};
use crate::models::{ActionType, EntityType, Requirement, User};
use crate::permissions::Permission;
use crate::repository::errors::RepoError;
use crate::repository::{
    ApprovalPolicyRepository, LookupRepository, RequirementWorkflowRecord,
    RequirementWorkflowRepository, RequirementWorkflowSave, RequirementsRepository,
    VersionApproval, WorkflowStatusUpsert, WorkflowTransitionInsert,
};
use crate::requirement_workflow::{
    self as model, EditResolveError, ExistingStatus, RequirementWorkflow, TransitionKind,
    WorkflowIssue, WorkflowState, WorkflowTransition,
};
use crate::status_enums::ApprovalState;

use super::project_service::ProjectBootstrap;
use super::verification_control_service::{CloseOutStatus, VerificationControlService};

/// Why a workflow operation was refused.
#[derive(Debug)]
pub enum WorkflowError {
    /// The workflow does not allow the operation (HTTP 422).
    Rule(String),
    /// The workflow document has errors (HTTP 422).
    Invalid(Vec<WorkflowIssue>),
    /// The actor lacks a permission the operation needs (HTTP 403).
    Forbidden(String),
    Repo(RepoError),
}

impl From<RepoError> for WorkflowError {
    fn from(value: RepoError) -> Self {
        WorkflowError::Repo(value)
    }
}

impl From<AuthorizationError> for WorkflowError {
    fn from(value: AuthorizationError) -> Self {
        match value {
            AuthorizationError::Forbidden => WorkflowError::Forbidden("permission denied".into()),
            AuthorizationError::Archived => WorkflowError::Repo(RepoError::Archived),
            AuthorizationError::Repository(error) => WorkflowError::Repo(error),
        }
    }
}

impl std::fmt::Display for WorkflowError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            WorkflowError::Rule(message) | WorkflowError::Forbidden(message) => {
                f.write_str(message)
            }
            WorkflowError::Invalid(issues) => {
                let messages: Vec<&str> = issues
                    .iter()
                    .filter(|i| i.severity == model::IssueSeverity::Error)
                    .map(|i| i.message.as_str())
                    .collect();
                write!(f, "The workflow has errors: {}", messages.join(" "))
            }
            WorkflowError::Repo(error) => write!(f, "{error}"),
        }
    }
}

/// A workflow as the API returns it.
#[derive(Debug, Clone, Serialize)]
pub struct WorkflowDocument {
    pub project_id: i32,
    #[serde(flatten)]
    pub workflow: RequirementWorkflow,
    pub issues: Vec<WorkflowIssue>,
    pub updated_at: Option<chrono::NaiveDateTime>,
    pub updated_by: Option<i32>,
}

/// What a create, edit or move does to the new version.
#[derive(Debug, Clone, PartialEq)]
pub struct WorkflowPlan {
    pub status_id: i32,
    /// Approval of the new version; `None` means draft.
    pub approval: Option<VersionApproval>,
    /// Set for moves and edit outcomes: what to record in the activity log.
    pub transition: Option<PlannedTransition>,
    /// The plan grants approval to the new version, so a delegated token
    /// also needs the `requirements:approve` scope.
    pub grants_approval: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PlannedTransition {
    pub kind: TransitionKind,
    pub label: String,
    pub from_status_id: i32,
    pub to_status_id: i32,
    pub reason: Option<String>,
}

/// A move out of a requirement's current state, and whether the actor can take it now.
#[derive(Debug, Clone, Serialize)]
pub struct AvailableMove {
    pub transition: WorkflowTransition,
    pub to_state: WorkflowState,
    pub allowed: bool,
    /// Why `allowed` is false.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blocked_reason: Option<String>,
}

pub struct RequirementWorkflowService<'a> {
    state: &'a AppState<DieselCachedRepo>,
}

fn record_to_model(
    record: &RequirementWorkflowRecord,
    statuses: &[crate::models::RequirementStatus],
    counts: &std::collections::HashMap<i32, i64>,
) -> RequirementWorkflow {
    let mut states: Vec<WorkflowState> = statuses
        .iter()
        .map(|status| {
            let row = record.states.iter().find(|r| r.status_id == status.id);
            WorkflowState {
                key: status.id.to_string(),
                status_id: Some(status.id),
                title: status.title.clone(),
                tag: status.tag.clone(),
                description: status.description.clone(),
                tag_color: status.tag_color.clone(),
                approval_level: row.and_then(|r| r.approval_level.clone()),
                is_initial: row.is_some_and(|r| r.is_initial),
                is_final: row.is_some_and(|r| r.is_final),
                requires_closed_out: row.is_some_and(|r| r.requires_closed_out),
                position: row.map_or(i32::MAX, |r| r.position),
                canvas_x: row.and_then(|r| r.canvas_x),
                canvas_y: row.and_then(|r| r.canvas_y),
                is_system: status.is_system,
                requirement_count: counts.get(&status.id).copied().unwrap_or(0),
            }
        })
        .collect();
    states.sort_by_key(|s| (s.position, s.status_id));
    for (index, state) in states.iter_mut().enumerate() {
        if state.position == i32::MAX {
            state.position = index as i32;
        }
    }
    let transitions = record
        .transitions
        .iter()
        .filter_map(|row| {
            Some(WorkflowTransition {
                id: Some(row.id),
                from_key: row.from_status_id.to_string(),
                to_key: row.to_status_id.to_string(),
                from_status_id: Some(row.from_status_id),
                to_status_id: Some(row.to_status_id),
                kind: TransitionKind::parse(&row.kind)?,
                label: row.label.clone(),
                reviewers_only: row.reviewers_only,
                requires_reason: row.requires_reason,
                position: row.position,
            })
        })
        .collect();
    RequirementWorkflow {
        enabled: record.enabled,
        states,
        transitions,
    }
}

fn stamp(state: ApprovalState, actor: &User) -> Option<VersionApproval> {
    let now = chrono::Utc::now().naive_utc();
    match state {
        ApprovalState::Draft => None,
        ApprovalState::Reviewed => Some(VersionApproval {
            state: state.to_db_string().into(),
            reviewed_by: Some(actor.id),
            reviewed_at: Some(now),
            ..Default::default()
        }),
        ApprovalState::Approved => Some(VersionApproval {
            state: state.to_db_string().into(),
            approved_by: Some(actor.id),
            approved_at: Some(now),
            ..Default::default()
        }),
    }
}

fn trimmed(reason: Option<&str>) -> Option<String> {
    reason
        .map(str::trim)
        .filter(|r| !r.is_empty())
        .map(str::to_string)
}

impl<'a> RequirementWorkflowService<'a> {
    pub fn new(state: &'a AppState<DieselCachedRepo>) -> Self {
        Self { state }
    }

    fn require(
        &self,
        actor: &User,
        project_id: i32,
        permission: Permission,
    ) -> Result<(), WorkflowError> {
        require_project_permission(&*self.state.repo_read(), actor, project_id, permission)?;
        Ok(())
    }

    fn require_reviewer(
        &self,
        actor: &User,
        project_id: i32,
        why: &str,
    ) -> Result<(), WorkflowError> {
        require_project_reviewer(&*self.state.repo_read(), actor, project_id).map_err(|error| {
            match error {
                AuthorizationError::Forbidden => {
                    WorkflowError::Forbidden(format!("Only project reviewers can {why}."))
                }
                other => other.into(),
            }
        })
    }

    fn require_other_approver(
        &self,
        actor: &User,
        project_id: i32,
        authors: &[i32],
    ) -> Result<(), WorkflowError> {
        let repo = self.state.repo_read();
        if is_author_kept_from_approving(&*repo, actor, project_id, authors)? {
            return Err(WorkflowError::Forbidden(AUTHOR_CANNOT_APPROVE.into()));
        }
        Ok(())
    }

    /// The project's workflow, enabled or not, with every status as a state.
    pub fn load(&self, project_id: i32) -> Result<RequirementWorkflow, RepoError> {
        let repo = self.state.repo_read();
        let record = repo.get_requirement_workflow(project_id)?;
        let statuses = repo.get_requirement_status_by_project(project_id)?;
        let counts = repo.count_requirements_by_status(project_id)?;
        Ok(record_to_model(&record, &statuses, &counts))
    }

    /// The project's workflow when it is enabled.
    pub fn active(&self, project_id: i32) -> Result<Option<RequirementWorkflow>, RepoError> {
        let record = self
            .state
            .repo_read()
            .get_requirement_workflow(project_id)?;
        if !record.enabled {
            return Ok(None);
        }
        self.load(project_id).map(Some)
    }

    fn document(
        &self,
        project_id: i32,
        workflow: RequirementWorkflow,
    ) -> Result<WorkflowDocument, RepoError> {
        let record = self
            .state
            .repo_read()
            .get_requirement_workflow(project_id)?;
        let issues = model::validate(&workflow);
        Ok(WorkflowDocument {
            project_id,
            workflow,
            issues,
            updated_at: record.updated_at,
            updated_by: record.updated_by,
        })
    }

    /// `GET`: the stored workflow. Needs read access to requirements.
    pub fn get(&self, actor: &User, project_id: i32) -> Result<WorkflowDocument, WorkflowError> {
        self.require(actor, project_id, Permission::ViewRequirements)?;
        let workflow = self.load(project_id)?;
        Ok(self.document(project_id, workflow)?)
    }

    /// The default workflow laid over the project's statuses. Nothing is stored.
    pub fn template(
        &self,
        actor: &User,
        project_id: i32,
    ) -> Result<WorkflowDocument, WorkflowError> {
        self.require(actor, project_id, Permission::ViewRequirements)?;
        let template = self.default_for(project_id)?;
        Ok(self.document(project_id, template)?)
    }

    fn default_for(&self, project_id: i32) -> Result<RequirementWorkflow, RepoError> {
        let current = self.load(project_id)?;
        let existing: Vec<ExistingStatus> = current
            .states
            .iter()
            .map(|s| ExistingStatus {
                status_id: s.status_id.unwrap_or_default(),
                title: s.title.clone(),
                tag: s.tag.clone(),
                description: s.description.clone(),
                tag_color: s.tag_color.clone(),
                is_system: s.is_system,
                requirement_count: s.requirement_count,
            })
            .collect();
        Ok(model::default_template(&existing))
    }

    /// Replace the project's workflow. Needs `ManageProjectConfiguration`.
    ///
    /// Statuses of the project that are not in the document are deleted;
    /// a status still used by a requirement version cannot be removed.
    pub fn save(
        &self,
        actor: &User,
        project_id: i32,
        workflow: RequirementWorkflow,
    ) -> Result<WorkflowDocument, WorkflowError> {
        self.require(actor, project_id, Permission::ManageProjectConfiguration)?;
        let before = self.load(project_id)?;
        let record = self.store(project_id, &before, &workflow, Some(actor.id))?;
        let saved = self.load(project_id)?;
        if let Ok(mut conn) = self.state.repo_read().inner_repo().get_conn() {
            let _ = Logger::log_custom(
                conn.as_mut(),
                &LogCtx::new(actor.id),
                ActionType::Update,
                EntityType::Project,
                Some(project_id),
                Some(project_id),
                serde_json::to_string(&before).ok(),
                serde_json::to_string(&saved).ok(),
                Some(if record.enabled {
                    "Requirement workflow saved (enabled)".into()
                } else {
                    "Requirement workflow saved (disabled)".into()
                }),
            );
        }
        Ok(self.document(project_id, saved)?)
    }

    fn store(
        &self,
        project_id: i32,
        before: &RequirementWorkflow,
        workflow: &RequirementWorkflow,
        actor_id: Option<i32>,
    ) -> Result<RequirementWorkflowRecord, WorkflowError> {
        let issues = model::validate(workflow);
        if !model::can_save(&issues, workflow.enabled) {
            return Err(WorkflowError::Invalid(issues));
        }
        let owned: HashSet<i32> = before.states.iter().filter_map(|s| s.status_id).collect();
        for state in &workflow.states {
            if let Some(id) = state.status_id
                && !owned.contains(&id)
            {
                return Err(WorkflowError::Rule(format!(
                    "Status {id} does not belong to this project."
                )));
            }
        }
        let kept: HashSet<i32> = workflow.states.iter().filter_map(|s| s.status_id).collect();
        let removed: Vec<&WorkflowState> = before
            .states
            .iter()
            .filter(|s| s.status_id.is_some_and(|id| !kept.contains(&id)))
            .collect();
        if let Some(system) = removed.iter().find(|s| s.is_system) {
            return Err(WorkflowError::Rule(format!(
                "'{}' is a default status and cannot be removed. Keep it in the workflow.",
                system.title
            )));
        }
        let save = RequirementWorkflowSave {
            enabled: workflow.enabled,
            states: workflow
                .states
                .iter()
                .map(|s| WorkflowStatusUpsert {
                    key: s.key.clone(),
                    status_id: s.status_id,
                    title: s.title.trim().to_string(),
                    tag: s.tag.trim().to_string(),
                    description: s.description.trim().to_string(),
                    tag_color: s.tag_color.clone().filter(|c| !c.trim().is_empty()),
                    approval_level: s.approval_level.clone(),
                    is_initial: s.is_initial,
                    is_final: s.is_final,
                    requires_closed_out: s.requires_closed_out,
                    position: s.position,
                    canvas_x: s.canvas_x,
                    canvas_y: s.canvas_y,
                })
                .collect(),
            transitions: workflow
                .transitions
                .iter()
                .map(|t| WorkflowTransitionInsert {
                    from_key: t.from_key.clone(),
                    to_key: t.to_key.clone(),
                    kind: t.kind.as_str().into(),
                    label: t.label.trim().to_string(),
                    reviewers_only: t.reviewers_only,
                    requires_reason: t.requires_reason,
                    position: t.position,
                })
                .collect(),
            remove_status_ids: removed.iter().filter_map(|s| s.status_id).collect(),
        };
        Ok(self
            .state
            .repo_write()
            .save_requirement_workflow(project_id, &save, actor_id)?)
    }

    /// Give a new project the default workflow, enabled. Called right after
    /// its default statuses are created.
    pub(crate) fn initialize_default_workflow(
        &self,
        bootstrap: &ProjectBootstrap,
    ) -> Result<(), RepoError> {
        let project_id = bootstrap.project_id();
        let before = self.load(project_id)?;
        let template = self.default_for(project_id)?;
        self.store(project_id, &before, &template, None)
            .map(|_| ())
            .map_err(|error| match error {
                WorkflowError::Repo(error) => error,
                other => RepoError::BadInput(other.to_string()),
            })
    }

    /// Where a new requirement starts. `None` when the workflow is disabled.
    pub fn plan_create(
        &self,
        project_id: i32,
        status_id: i32,
    ) -> Result<Option<WorkflowPlan>, WorkflowError> {
        let Some(workflow) = self.active(project_id)? else {
            return Ok(None);
        };
        let Some(initial) = workflow.initial_state() else {
            return Err(WorkflowError::Rule(
                "The workflow has no initial state.".into(),
            ));
        };
        if initial.status_id != Some(status_id) {
            return Err(WorkflowError::Rule(format!(
                "New requirements start in '{}'.",
                initial.title
            )));
        }
        Ok(Some(WorkflowPlan {
            status_id,
            approval: None,
            transition: None,
            grants_approval: false,
        }))
    }

    /// Plan a move of `requirement` to `to_status_id`. `None` when the workflow is disabled.
    pub fn plan_move(
        &self,
        actor: &User,
        requirement: &Requirement,
        to_status_id: i32,
        reason: Option<&str>,
    ) -> Result<Option<WorkflowPlan>, WorkflowError> {
        let Some(workflow) = self.active(requirement.project_id)? else {
            return Ok(None);
        };
        self.plan_move_in(&workflow, actor, requirement, to_status_id, reason)
            .map(Some)
    }

    fn plan_move_in(
        &self,
        workflow: &RequirementWorkflow,
        actor: &User,
        requirement: &Requirement,
        to_status_id: i32,
        reason: Option<&str>,
    ) -> Result<WorkflowPlan, WorkflowError> {
        let from = workflow.state_by_id(requirement.status_id);
        let to = workflow.state_by_id(to_status_id).ok_or_else(|| {
            WorkflowError::Rule("The target state is not in this project's workflow.".into())
        })?;
        let Some(transition) = workflow.find_move(requirement.status_id, to_status_id) else {
            let from_title = from.map_or("its current state", |s| s.title.as_str());
            let options: Vec<String> = workflow
                .moves_from(requirement.status_id)
                .iter()
                .filter_map(|t| t.to_status_id.and_then(|id| workflow.state_by_id(id)))
                .map(|s| format!("'{}'", s.title))
                .collect();
            return Err(WorkflowError::Rule(if options.is_empty() {
                format!("A requirement in '{from_title}' cannot move.")
            } else {
                format!(
                    "A requirement in '{from_title}' can move to {} only.",
                    options.join(", ")
                )
            }));
        };
        self.require(actor, requirement.project_id, Permission::EditRequirements)?;
        let current =
            ApprovalState::from_db_string(&requirement.approval_state).unwrap_or_default();
        let next = model::approval_after_move(to, current);
        if transition.reviewers_only || model::raises_approval(current, next) {
            self.require_reviewer(
                actor,
                requirement.project_id,
                &format!("move a requirement to '{}'", to.title),
            )?;
        }
        if next == ApprovalState::Approved
            && next != current
            && let Some(version_id) = requirement.current_version_id
        {
            let authors = self
                .state
                .repo_read()
                .get_requirement_version_authors(version_id)?;
            self.require_other_approver(actor, requirement.project_id, &authors)?;
        }
        let reason = trimmed(reason);
        if transition.requires_reason && reason.is_none() {
            return Err(WorkflowError::Rule(format!(
                "Moving to '{}' needs a reason.",
                to.title
            )));
        }
        if to.requires_closed_out {
            let view = VerificationControlService::new(self.state)
                .requirement_close_out(requirement.project_id, requirement.id)?;
            if view.close_out.status != CloseOutStatus::Closed {
                return Err(WorkflowError::Rule(format!(
                    "'{}' needs a closed verification close-out: {}.",
                    to.title, view.close_out.reason
                )));
            }
        }
        let approval = if next == current {
            self.current_approval(requirement)?
        } else {
            stamp(next, actor)
        };
        Ok(WorkflowPlan {
            status_id: to_status_id,
            approval,
            grants_approval: next != current && next != ApprovalState::Draft,
            transition: Some(PlannedTransition {
                kind: TransitionKind::Move,
                label: transition.label.clone(),
                from_status_id: requirement.status_id,
                to_status_id,
                reason,
            }),
        })
    }

    /// The current version's approval, to carry over unchanged.
    fn current_approval(
        &self,
        requirement: &Requirement,
    ) -> Result<Option<VersionApproval>, RepoError> {
        let Some(version_id) = requirement.current_version_id else {
            return Ok(None);
        };
        let version = self
            .state
            .repo_read()
            .get_requirement_version_by_id(version_id)?;
        if version.approval_state == ApprovalState::Draft.to_db_string() {
            return Ok(None);
        }
        Ok(Some(VersionApproval {
            state: version.approval_state,
            approved_by: version.approved_by,
            approved_at: version.approved_at,
            reviewed_by: version.reviewed_by,
            reviewed_at: version.reviewed_at,
        }))
    }

    /// Plan an edit of `requirement`'s text. `requested_status_id` is the
    /// status the client sent, if any. `None` when the workflow is disabled.
    pub fn plan_edit(
        &self,
        actor: &User,
        requirement: &Requirement,
        requested_status_id: Option<i32>,
        change_kind: Option<&str>,
        reason: Option<&str>,
    ) -> Result<Option<WorkflowPlan>, WorkflowError> {
        let Some(workflow) = self.active(requirement.project_id)? else {
            return Ok(None);
        };
        let from_title = workflow
            .state_by_id(requirement.status_id)
            .map_or_else(|| "its state".to_string(), |s| format!("'{}'", s.title));
        let outcome = workflow
            .resolve_edit(requirement.status_id, change_kind)
            .map_err(|error| match error {
                EditResolveError::ChangeKindRequired { options } => WorkflowError::Rule(format!(
                    "Editing a requirement in {from_title} needs a change kind: {}.",
                    options.join(", ")
                )),
                EditResolveError::UnknownChangeKind { given, options } => {
                    WorkflowError::Rule(format!(
                        "'{given}' is not a change kind of {from_title}; choose {}.",
                        options.join(", ")
                    ))
                }
            })?;
        let target_id = outcome
            .and_then(|t| t.to_status_id)
            .unwrap_or(requirement.status_id);
        if let Some(requested) = requested_status_id
            && requested != requirement.status_id
            && requested != target_id
        {
            return Err(WorkflowError::Rule(
                "Edit the text and change the state in separate steps.".into(),
            ));
        }
        let next = workflow
            .state_by_id(target_id)
            .map_or(ApprovalState::Draft, model::approval_after_edit);
        let target_title = workflow
            .state_by_id(target_id)
            .map_or("this state", |s| s.title.as_str())
            .to_string();
        if outcome.is_some_and(|t| t.reviewers_only) || next != ApprovalState::Draft {
            self.require_reviewer(
                actor,
                requirement.project_id,
                &format!("save this kind of change in '{target_title}'"),
            )?;
        }
        if next == ApprovalState::Approved {
            // The new version would be approved by whoever is writing it.
            self.require_other_approver(actor, requirement.project_id, &[actor.id])?;
        }
        let reason = trimmed(reason);
        if outcome.is_some_and(|t| t.requires_reason) && reason.is_none() {
            return Err(WorkflowError::Rule(format!(
                "This change kind needs a reason ({}).",
                outcome.map(|t| t.label.as_str()).unwrap_or_default()
            )));
        }
        Ok(Some(WorkflowPlan {
            status_id: target_id,
            approval: stamp(next, actor),
            grants_approval: next != ApprovalState::Draft,
            transition: outcome.map(|t| PlannedTransition {
                kind: TransitionKind::Edit,
                label: t.label.clone(),
                from_status_id: requirement.status_id,
                to_status_id: target_id,
                reason,
            }),
        }))
    }

    /// Plan a legacy approval request (`PUT …/approval`) as a move to the one
    /// state that carries the requested approval. `None` when the workflow is disabled.
    pub fn plan_approval(
        &self,
        actor: &User,
        requirement: &Requirement,
        target: ApprovalState,
    ) -> Result<Option<WorkflowPlan>, WorkflowError> {
        let Some(workflow) = self.active(requirement.project_id)? else {
            return Ok(None);
        };
        let candidates: Vec<i32> = workflow
            .moves_from(requirement.status_id)
            .iter()
            .filter_map(|t| t.to_status_id)
            .filter(|id| {
                workflow.state_by_id(*id).and_then(WorkflowState::approval) == Some(target)
            })
            .collect();
        match candidates.as_slice() {
            [only] => self
                .plan_move_in(&workflow, actor, requirement, *only, None)
                .map(Some),
            [] => Err(WorkflowError::Rule(format!(
                "This project uses a requirement workflow: no move from the current state leads to '{}'. Use a workflow transition.",
                target.to_db_string()
            ))),
            _ => Err(WorkflowError::Rule(
                "This project uses a requirement workflow: several states carry that approval. Use a workflow transition.".into(),
            )),
        }
    }

    /// Moves out of the requirement's state, each marked as allowed or not for `actor`.
    pub fn available_moves(
        &self,
        actor: &User,
        requirement: &Requirement,
    ) -> Result<Vec<AvailableMove>, WorkflowError> {
        self.require(actor, requirement.project_id, Permission::ViewRequirements)?;
        let Some(workflow) = self.active(requirement.project_id)? else {
            return Ok(Vec::new());
        };
        let mut moves = Vec::new();
        for transition in workflow.moves_from(requirement.status_id) {
            let Some(to) = transition
                .to_status_id
                .and_then(|id| workflow.state_by_id(id))
            else {
                continue;
            };
            // Probe with a placeholder reason: the reason is asked at move time.
            let probe = self.plan_move_in(
                &workflow,
                actor,
                requirement,
                to.status_id.unwrap_or_default(),
                Some("probe"),
            );
            let blocked_reason = match probe {
                Ok(_) => None,
                Err(WorkflowError::Repo(error)) => return Err(WorkflowError::Repo(error)),
                Err(other) => Some(other.to_string()),
            };
            moves.push(AvailableMove {
                transition: transition.clone(),
                to_state: to.clone(),
                allowed: blocked_reason.is_none(),
                blocked_reason,
            });
        }
        Ok(moves)
    }

    /// Record a planned transition, with its reason, in the activity log.
    pub fn log_transition(&self, actor: &User, requirement: &Requirement, plan: &WorkflowPlan) {
        let Some(transition) = &plan.transition else {
            return;
        };
        let Ok(mut conn) = self.state.repo_read().inner_repo().get_conn() else {
            return;
        };
        let titles = self
            .state
            .repo_read()
            .get_requirement_status_by_project(requirement.project_id)
            .unwrap_or_default();
        let title = |id: i32| {
            titles
                .iter()
                .find(|s| s.id == id)
                .map_or_else(|| id.to_string(), |s| s.title.clone())
        };
        let what = match transition.kind {
            TransitionKind::Move => "Workflow move",
            TransitionKind::Edit => "Workflow edit",
        };
        let label = if transition.label.is_empty() {
            String::new()
        } else {
            format!(" ({})", transition.label)
        };
        let mut description = format!(
            "{what}{label}: {} → {}",
            title(transition.from_status_id),
            title(transition.to_status_id)
        );
        if let Some(reason) = &transition.reason {
            description.push_str(&format!(". Reason: {reason}"));
        }
        let _ = Logger::log_custom(
            conn.as_mut(),
            &LogCtx::new(actor.id),
            ActionType::StatusChange,
            EntityType::Requirement,
            Some(requirement.id),
            Some(requirement.project_id),
            Some(serde_json::json!({"status_id": transition.from_status_id}).to_string()),
            Some(
                serde_json::json!({
                    "status_id": transition.to_status_id,
                    "transition": transition.label,
                    "kind": transition.kind,
                    "reason": transition.reason,
                })
                .to_string(),
            ),
            Some(description),
        );
    }
}
