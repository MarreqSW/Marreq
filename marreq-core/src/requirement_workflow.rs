// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Marreq

//! Configurable requirement workflow.
//!
//! A project's requirement statuses are the states of its workflow. Each state
//! says which approval a version takes when it enters the state, and the
//! transitions say how a requirement may move:
//!
//! - a **move** changes the state without editing the text;
//! - an **edit** outcome says in which state the new version starts after its
//!   text is edited. When a state has several outcomes, the editor picks one by
//!   its change kind (the transition label).
//!
//! Approval stays version-level and system-controlled: entering a state whose
//! approval is higher than the current one always needs a project reviewer,
//! whatever the configuration says. A project whose workflow is disabled keeps
//! the legacy behavior.
//!
//! This module holds the pure model: types, validation, the default template
//! and the rules that resolve a move or an edit. Persistence and permission
//! checks live in the repository and in `RequirementWorkflowService`.

use std::collections::{HashMap, HashSet, VecDeque};

use serde::{Deserialize, Serialize};

use crate::status_enums::ApprovalState;

/// Longest transition label (database column width).
pub const MAX_LABEL_LEN: usize = 80;

/// What a transition does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransitionKind {
    /// A status change without editing the text.
    Move,
    /// Where a new version starts after its text is edited.
    Edit,
}

impl TransitionKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            TransitionKind::Move => "move",
            TransitionKind::Edit => "edit",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "move" => Some(TransitionKind::Move),
            "edit" => Some(TransitionKind::Edit),
            _ => None,
        }
    }
}

/// Parse an approval level as stored and sent on the wire (`draft`, `reviewed`, `approved`).
pub fn parse_approval_level(value: &str) -> Option<ApprovalState> {
    ApprovalState::from_db_string(value)
}

fn approval_rank(state: ApprovalState) -> u8 {
    match state {
        ApprovalState::Draft => 0,
        ApprovalState::Reviewed => 1,
        ApprovalState::Approved => 2,
    }
}

/// Whether going from `current` to `next` raises the approval of the text.
/// Raising approval always requires a project reviewer.
pub fn raises_approval(current: ApprovalState, next: ApprovalState) -> bool {
    approval_rank(next) > approval_rank(current)
}

/// One state of a workflow. `key` identifies the state inside one workflow
/// document: the status id as a string for saved states, any unique string for
/// a state that does not exist yet.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkflowState {
    pub key: String,
    #[serde(default)]
    pub status_id: Option<i32>,
    pub title: String,
    pub tag: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub tag_color: Option<String>,
    /// `draft`, `reviewed` or `approved`; `None` keeps the previous approval on moves.
    #[serde(default)]
    pub approval_level: Option<String>,
    #[serde(default)]
    pub is_initial: bool,
    #[serde(default)]
    pub is_final: bool,
    #[serde(default)]
    pub requires_closed_out: bool,
    #[serde(default)]
    pub position: i32,
    #[serde(default)]
    pub canvas_x: Option<f32>,
    #[serde(default)]
    pub canvas_y: Option<f32>,
    /// Read-only: a seeded status.
    #[serde(default)]
    pub is_system: bool,
    /// Read-only: requirements whose current version is in this state.
    #[serde(default)]
    pub requirement_count: i64,
}

impl WorkflowState {
    pub fn approval(&self) -> Option<ApprovalState> {
        self.approval_level
            .as_deref()
            .and_then(parse_approval_level)
    }
}

/// One transition of a workflow, between two state keys.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkflowTransition {
    #[serde(default)]
    pub id: Option<i32>,
    pub from_key: String,
    pub to_key: String,
    #[serde(default)]
    pub from_status_id: Option<i32>,
    #[serde(default)]
    pub to_status_id: Option<i32>,
    pub kind: TransitionKind,
    /// Action name of a move, or the change kind of an edit outcome.
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub reviewers_only: bool,
    #[serde(default)]
    pub requires_reason: bool,
    #[serde(default)]
    pub position: i32,
}

/// A project's requirement workflow.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RequirementWorkflow {
    pub enabled: bool,
    pub states: Vec<WorkflowState>,
    pub transitions: Vec<WorkflowTransition>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IssueSeverity {
    /// Blocks enabling (or, for structural problems, saving) the workflow.
    Error,
    /// Worth fixing; does not block.
    Warning,
}

/// A problem found by [`validate`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkflowIssue {
    pub severity: IssueSeverity,
    pub code: String,
    pub message: String,
    /// Key of the state the issue is about, when there is one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state_key: Option<String>,
}

/// Codes of problems that make a workflow impossible to store, enabled or not.
const STRUCTURAL: &[&str] = &[
    "duplicate_key",
    "empty_title",
    "empty_tag",
    "duplicate_title",
    "duplicate_tag",
    "invalid_approval_level",
    "unknown_state",
    "self_move",
    "duplicate_transition",
    "label_too_long",
    "multiple_initial",
];

impl WorkflowIssue {
    fn new(severity: IssueSeverity, code: &str, message: String, state_key: Option<&str>) -> Self {
        Self {
            severity,
            code: code.to_string(),
            message,
            state_key: state_key.map(str::to_string),
        }
    }

    /// Whether the problem prevents storing the workflow at all.
    pub fn is_structural(&self) -> bool {
        self.severity == IssueSeverity::Error && STRUCTURAL.contains(&self.code.as_str())
    }
}

/// Validate a workflow document. Errors with a structural code block saving;
/// any error blocks enabling the workflow.
pub fn validate(workflow: &RequirementWorkflow) -> Vec<WorkflowIssue> {
    use IssueSeverity::{Error, Warning};
    let mut issues = Vec::new();
    let mut by_key: HashMap<&str, &WorkflowState> = HashMap::new();
    let mut titles = HashSet::new();
    let mut tags = HashSet::new();

    for state in &workflow.states {
        let key = state.key.as_str();
        if by_key.insert(key, state).is_some() {
            issues.push(WorkflowIssue::new(
                Error,
                "duplicate_key",
                format!("Two states use the key '{key}'."),
                Some(key),
            ));
        }
        let title = state.title.trim();
        if title.is_empty() {
            issues.push(WorkflowIssue::new(
                Error,
                "empty_title",
                "A state needs a name.".into(),
                Some(key),
            ));
        } else if !titles.insert(title.to_lowercase()) {
            issues.push(WorkflowIssue::new(
                Error,
                "duplicate_title",
                format!("Two states are called '{title}'."),
                Some(key),
            ));
        }
        let tag = state.tag.trim();
        if tag.is_empty() {
            issues.push(WorkflowIssue::new(
                Error,
                "empty_tag",
                format!("State '{title}' needs a tag."),
                Some(key),
            ));
        } else if !tags.insert(tag.to_lowercase()) {
            issues.push(WorkflowIssue::new(
                Error,
                "duplicate_tag",
                format!("Two states use the tag '{tag}'."),
                Some(key),
            ));
        }
        if let Some(level) = &state.approval_level
            && parse_approval_level(level).is_none()
        {
            issues.push(WorkflowIssue::new(
                Error,
                "invalid_approval_level",
                format!("State '{title}' has an unknown approval '{level}'."),
                Some(key),
            ));
        }
    }

    let initial: Vec<&WorkflowState> = workflow.states.iter().filter(|s| s.is_initial).collect();
    match initial.as_slice() {
        [] => issues.push(WorkflowIssue::new(
            Error,
            "no_initial",
            "Choose the state new requirements start in.".into(),
            None,
        )),
        [only] => {
            if only.approval().is_some_and(|a| a != ApprovalState::Draft) {
                issues.push(WorkflowIssue::new(
                    Error,
                    "initial_preapproved",
                    format!(
                        "New requirements cannot start approved: '{}' must not carry approval.",
                        only.title
                    ),
                    Some(&only.key),
                ));
            }
            if only.is_final {
                issues.push(WorkflowIssue::new(
                    Error,
                    "initial_final",
                    format!("The initial state '{}' cannot be final.", only.title),
                    Some(&only.key),
                ));
            }
        }
        _ => issues.push(WorkflowIssue::new(
            Error,
            "multiple_initial",
            "Only one state can be the initial state.".into(),
            None,
        )),
    }

    let mut moves = HashSet::new();
    let mut edits = HashSet::new();
    let mut edit_outcomes: HashMap<&str, usize> = HashMap::new();
    for transition in &workflow.transitions {
        let from = by_key.get(transition.from_key.as_str());
        let to = by_key.get(transition.to_key.as_str());
        if from.is_none() || to.is_none() {
            issues.push(WorkflowIssue::new(
                Error,
                "unknown_state",
                "A transition refers to a state that is not in the workflow.".into(),
                None,
            ));
            continue;
        }
        let (from, to) = (from.unwrap(), to.unwrap());
        if transition.label.chars().count() > MAX_LABEL_LEN {
            issues.push(WorkflowIssue::new(
                Error,
                "label_too_long",
                format!("Transition names are limited to {MAX_LABEL_LEN} characters."),
                Some(&from.key),
            ));
        }
        match transition.kind {
            TransitionKind::Move => {
                if from.key == to.key {
                    issues.push(WorkflowIssue::new(
                        Error,
                        "self_move",
                        format!("'{}' cannot move to itself.", from.title),
                        Some(&from.key),
                    ));
                }
                if !moves.insert((from.key.as_str(), to.key.as_str())) {
                    issues.push(WorkflowIssue::new(
                        Error,
                        "duplicate_transition",
                        format!("'{}' → '{}' is defined twice.", from.title, to.title),
                        Some(&from.key),
                    ));
                }
                if from.is_final {
                    issues.push(WorkflowIssue::new(
                        Error,
                        "final_has_moves",
                        format!("'{}' is final, so nothing can move out of it.", from.title),
                        Some(&from.key),
                    ));
                }
            }
            TransitionKind::Edit => {
                let label = transition.label.trim().to_lowercase();
                if !edits.insert((from.key.as_str(), label)) {
                    issues.push(WorkflowIssue::new(
                        Error,
                        "duplicate_transition",
                        format!(
                            "'{}' has two edit outcomes with the same change kind.",
                            from.title
                        ),
                        Some(&from.key),
                    ));
                }
                *edit_outcomes.entry(from.key.as_str()).or_default() += 1;
            }
        }
    }

    for transition in workflow
        .transitions
        .iter()
        .filter(|t| t.kind == TransitionKind::Edit && t.label.trim().is_empty())
    {
        if edit_outcomes
            .get(transition.from_key.as_str())
            .is_some_and(|count| *count > 1)
            && let Some(from) = by_key.get(transition.from_key.as_str())
        {
            issues.push(WorkflowIssue::new(
                Error,
                "edit_label_required",
                format!(
                    "'{}' has several edit outcomes: name each change kind so editors can pick.",
                    from.title
                ),
                Some(&from.key),
            ));
        }
    }

    for state in &workflow.states {
        let approval = state.approval().unwrap_or(ApprovalState::Draft);
        if approval != ApprovalState::Draft && !edit_outcomes.contains_key(state.key.as_str()) {
            issues.push(WorkflowIssue::new(
                Error,
                "approved_state_without_edit_outcome",
                format!(
                    "'{}' carries approval, so say where a requirement goes when its text is edited.",
                    state.title
                ),
                Some(&state.key),
            ));
        }
    }

    if let [only] = initial.as_slice() {
        let reachable = reachable_from(workflow, &only.key);
        for state in &workflow.states {
            if !reachable.contains(state.key.as_str()) {
                issues.push(WorkflowIssue::new(
                    Warning,
                    "unreachable",
                    format!("No path leads from '{}' to '{}'.", only.title, state.title),
                    Some(&state.key),
                ));
            }
        }
    }
    for state in &workflow.states {
        let has_moves = workflow
            .transitions
            .iter()
            .any(|t| t.kind == TransitionKind::Move && t.from_key == state.key);
        if !state.is_final && !has_moves {
            issues.push(WorkflowIssue::new(
                Warning,
                "dead_end",
                format!(
                    "Nothing moves out of '{}'. Mark it final or add a transition.",
                    state.title
                ),
                Some(&state.key),
            ));
        }
    }

    issues
}

fn reachable_from<'a>(workflow: &'a RequirementWorkflow, start: &'a str) -> HashSet<&'a str> {
    let mut seen = HashSet::from([start]);
    let mut queue = VecDeque::from([start]);
    while let Some(key) = queue.pop_front() {
        for transition in workflow.transitions.iter().filter(|t| t.from_key == key) {
            if seen.insert(transition.to_key.as_str()) {
                queue.push_back(transition.to_key.as_str());
            }
        }
    }
    seen
}

/// Whether the issues allow storing the workflow with `enabled`.
pub fn can_save(issues: &[WorkflowIssue], enabled: bool) -> bool {
    !issues
        .iter()
        .any(|issue| issue.severity == IssueSeverity::Error && (enabled || issue.is_structural()))
}

/// Why an edit could not be placed in the workflow.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EditResolveError {
    /// The state has several edit outcomes and none was chosen.
    ChangeKindRequired { options: Vec<String> },
    /// The chosen change kind is not one of the state's outcomes.
    UnknownChangeKind { given: String, options: Vec<String> },
}

impl RequirementWorkflow {
    pub fn state_by_id(&self, status_id: i32) -> Option<&WorkflowState> {
        self.states.iter().find(|s| s.status_id == Some(status_id))
    }

    pub fn initial_state(&self) -> Option<&WorkflowState> {
        self.states.iter().find(|s| s.is_initial)
    }

    /// Moves out of a state, in display order.
    pub fn moves_from(&self, status_id: i32) -> Vec<&WorkflowTransition> {
        let mut moves: Vec<_> = self
            .transitions
            .iter()
            .filter(|t| t.kind == TransitionKind::Move && t.from_status_id == Some(status_id))
            .collect();
        moves.sort_by_key(|t| t.position);
        moves
    }

    /// Edit outcomes of a state, in display order.
    pub fn edit_outcomes(&self, status_id: i32) -> Vec<&WorkflowTransition> {
        let mut edits: Vec<_> = self
            .transitions
            .iter()
            .filter(|t| t.kind == TransitionKind::Edit && t.from_status_id == Some(status_id))
            .collect();
        edits.sort_by_key(|t| t.position);
        edits
    }

    pub fn find_move(&self, from: i32, to: i32) -> Option<&WorkflowTransition> {
        self.transitions.iter().find(|t| {
            t.kind == TransitionKind::Move
                && t.from_status_id == Some(from)
                && t.to_status_id == Some(to)
        })
    }

    /// The edit outcome for a requirement in `status_id`. `Ok(None)` means the
    /// state has no edit outcome: the new version stays in the same state.
    pub fn resolve_edit(
        &self,
        status_id: i32,
        change_kind: Option<&str>,
    ) -> Result<Option<&WorkflowTransition>, EditResolveError> {
        let outcomes = self.edit_outcomes(status_id);
        let options: Vec<String> = outcomes.iter().map(|t| t.label.clone()).collect();
        let wanted = change_kind.map(str::trim).filter(|k| !k.is_empty());
        match (outcomes.as_slice(), wanted) {
            ([], _) => Ok(None),
            ([only], None) => Ok(Some(only)),
            (_, None) => Err(EditResolveError::ChangeKindRequired { options }),
            (_, Some(kind)) => outcomes
                .iter()
                .find(|t| t.label.trim().eq_ignore_ascii_case(kind))
                .copied()
                .map(Some)
                .ok_or(EditResolveError::UnknownChangeKind {
                    given: kind.to_string(),
                    options,
                }),
        }
    }
}

/// Approval a version takes after a move into `target`.
pub fn approval_after_move(target: &WorkflowState, current: ApprovalState) -> ApprovalState {
    target.approval().unwrap_or(current)
}

/// Approval a new version takes after an edit lands it in `target`.
pub fn approval_after_edit(target: &WorkflowState) -> ApprovalState {
    target.approval().unwrap_or(ApprovalState::Draft)
}

struct TemplateState {
    key: &'static str,
    title: &'static str,
    tag: &'static str,
    description: &'static str,
    color: &'static str,
    approval: Option<&'static str>,
    is_initial: bool,
    is_final: bool,
    requires_closed_out: bool,
    x: f32,
    y: f32,
    /// Tags and titles of earlier default statuses this state replaces.
    legacy: &'static [&'static str],
}

const TEMPLATE_STATES: &[TemplateState] = &[
    TemplateState {
        key: "draft",
        title: "Draft",
        tag: "Drf",
        description: "Being written. Anyone who can edit may change it.",
        color: "#64748b",
        approval: Some("draft"),
        is_initial: true,
        is_final: false,
        requires_closed_out: false,
        x: 0.0,
        y: 120.0,
        legacy: &["draft"],
    },
    TemplateState {
        key: "in_review",
        title: "In review",
        tag: "Rev",
        description: "Submitted for review. Editing sends it back to Draft.",
        color: "#d97706",
        approval: Some("draft"),
        is_initial: false,
        is_final: false,
        requires_closed_out: false,
        x: 270.0,
        y: 120.0,
        legacy: &["pro", "proposal"],
    },
    TemplateState {
        key: "approved",
        title: "Approved",
        tag: "App",
        description: "The current version is formally approved.",
        color: "#2563eb",
        approval: Some("approved"),
        is_initial: false,
        is_final: false,
        requires_closed_out: false,
        x: 540.0,
        y: 120.0,
        legacy: &["acc", "accepted"],
    },
    TemplateState {
        key: "verified",
        title: "Verified",
        tag: "Ver",
        description: "Approved, and its verification close-out is closed.",
        color: "#16a34a",
        approval: Some("approved"),
        is_initial: false,
        is_final: false,
        requires_closed_out: true,
        x: 810.0,
        y: 120.0,
        legacy: &["fsh", "finished"],
    },
    TemplateState {
        key: "rejected",
        title: "Rejected",
        tag: "Rej",
        description: "Not accepted. Reopen it to rework the text.",
        color: "#dc2626",
        approval: Some("draft"),
        is_initial: false,
        is_final: false,
        requires_closed_out: false,
        x: 270.0,
        y: 330.0,
        legacy: &[],
    },
    TemplateState {
        key: "obsolete",
        title: "Obsolete",
        tag: "Obs",
        description: "No longer applies. Kept for history.",
        color: "#57534e",
        approval: None,
        is_initial: false,
        is_final: true,
        requires_closed_out: false,
        x: 675.0,
        y: 330.0,
        legacy: &["can", "cancelled"],
    },
];

/// (from, to, kind, label, reviewers_only, requires_reason)
const TEMPLATE_TRANSITIONS: &[(&str, &str, TransitionKind, &str, bool, bool)] = &[
    (
        "draft",
        "in_review",
        TransitionKind::Move,
        "Submit",
        false,
        false,
    ),
    (
        "in_review",
        "approved",
        TransitionKind::Move,
        "Approve",
        true,
        false,
    ),
    (
        "in_review",
        "draft",
        TransitionKind::Move,
        "Request changes",
        true,
        false,
    ),
    (
        "in_review",
        "rejected",
        TransitionKind::Move,
        "Reject",
        true,
        true,
    ),
    (
        "rejected",
        "draft",
        TransitionKind::Move,
        "Reopen",
        false,
        false,
    ),
    (
        "approved",
        "verified",
        TransitionKind::Move,
        "Mark verified",
        false,
        false,
    ),
    (
        "verified",
        "approved",
        TransitionKind::Move,
        "Reopen verification",
        false,
        false,
    ),
    (
        "approved",
        "obsolete",
        TransitionKind::Move,
        "Retire",
        true,
        true,
    ),
    (
        "verified",
        "obsolete",
        TransitionKind::Move,
        "Retire",
        true,
        true,
    ),
    ("in_review", "draft", TransitionKind::Edit, "", false, false),
    ("rejected", "draft", TransitionKind::Edit, "", false, false),
    (
        "approved",
        "in_review",
        TransitionKind::Edit,
        "",
        false,
        false,
    ),
    (
        "verified",
        "in_review",
        TransitionKind::Edit,
        "Substantive",
        false,
        false,
    ),
    (
        "verified",
        "approved",
        TransitionKind::Edit,
        "Editorial",
        true,
        true,
    ),
];

/// Existing status a template state can take over.
#[derive(Debug, Clone)]
pub struct ExistingStatus {
    pub status_id: i32,
    pub title: String,
    pub tag: String,
    pub description: String,
    pub tag_color: Option<String>,
    pub is_system: bool,
    pub requirement_count: i64,
}

/// The default workflow, laid over a project's existing statuses.
///
/// A template state takes over the existing status with the same tag or title,
/// or one of the earlier defaults it replaces (Proposal becomes In review,
/// Accepted becomes Approved, Finished becomes Verified, Cancelled becomes
/// Obsolete). Other existing statuses stay in the workflow without transitions,
/// so no requirement loses its status. Nothing is stored: the result is a
/// proposal to review and save.
pub fn default_template(existing: &[ExistingStatus]) -> RequirementWorkflow {
    let mut taken: HashSet<i32> = HashSet::new();
    let mut keys: HashMap<&str, String> = HashMap::new();
    let mut states = Vec::new();
    let matches = |status: &ExistingStatus, names: &[&str]| {
        let tag = status.tag.trim().to_lowercase();
        let title = status.title.trim().to_lowercase();
        names.iter().any(|name| *name == tag || *name == title)
    };
    for (position, template) in TEMPLATE_STATES.iter().enumerate() {
        let own = [template.tag.to_lowercase(), template.title.to_lowercase()];
        let own: Vec<&str> = own.iter().map(String::as_str).collect();
        let found = existing
            .iter()
            .find(|s| !taken.contains(&s.status_id) && matches(s, &own))
            .or_else(|| {
                existing
                    .iter()
                    .find(|s| !taken.contains(&s.status_id) && matches(s, template.legacy))
            });
        let (key, status_id, is_system, count) = match found {
            Some(status) => {
                taken.insert(status.status_id);
                (
                    status.status_id.to_string(),
                    Some(status.status_id),
                    status.is_system,
                    status.requirement_count,
                )
            }
            None => (format!("new:{}", template.key), None, false, 0),
        };
        keys.insert(template.key, key.clone());
        states.push(WorkflowState {
            key,
            status_id,
            title: template.title.into(),
            tag: template.tag.into(),
            description: template.description.into(),
            tag_color: Some(template.color.into()),
            approval_level: template.approval.map(str::to_string),
            is_initial: template.is_initial,
            is_final: template.is_final,
            requires_closed_out: template.requires_closed_out,
            position: position as i32,
            canvas_x: Some(template.x),
            canvas_y: Some(template.y),
            is_system,
            requirement_count: count,
        });
    }
    let extras = existing.iter().filter(|s| !taken.contains(&s.status_id));
    for (extra_position, status) in (TEMPLATE_STATES.len() as i32..).zip(extras) {
        states.push(WorkflowState {
            key: status.status_id.to_string(),
            status_id: Some(status.status_id),
            title: status.title.clone(),
            tag: status.tag.clone(),
            description: status.description.clone(),
            tag_color: status.tag_color.clone(),
            approval_level: None,
            is_initial: false,
            is_final: false,
            requires_closed_out: false,
            position: extra_position,
            canvas_x: Some(1080.0),
            canvas_y: Some(120.0 + 110.0 * (extra_position - TEMPLATE_STATES.len() as i32) as f32),
            is_system: status.is_system,
            requirement_count: status.requirement_count,
        });
    }
    let transitions = TEMPLATE_TRANSITIONS
        .iter()
        .enumerate()
        .map(
            |(position, (from, to, kind, label, reviewers_only, requires_reason))| {
                let from_key = keys[from].clone();
                let to_key = keys[to].clone();
                WorkflowTransition {
                    id: None,
                    from_status_id: from_key.parse().ok(),
                    to_status_id: to_key.parse().ok(),
                    from_key,
                    to_key,
                    kind: *kind,
                    label: (*label).into(),
                    reviewers_only: *reviewers_only,
                    requires_reason: *requires_reason,
                    position: position as i32,
                }
            },
        )
        .collect();
    RequirementWorkflow {
        enabled: true,
        states,
        transitions,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn legacy_defaults() -> Vec<ExistingStatus> {
        [
            (1, "Draft", "Drf"),
            (2, "Proposal", "Pro"),
            (3, "Accepted", "Acc"),
            (4, "Rejected", "Rej"),
            (5, "Cancelled", "Can"),
            (6, "Finished", "Fsh"),
        ]
        .into_iter()
        .map(|(id, title, tag)| ExistingStatus {
            status_id: id,
            title: title.into(),
            tag: tag.into(),
            description: String::new(),
            tag_color: None,
            is_system: true,
            requirement_count: 0,
        })
        .collect()
    }

    /// The template with every state saved (keys become status ids).
    fn saved_default() -> RequirementWorkflow {
        default_template(&legacy_defaults())
    }

    fn id_of(workflow: &RequirementWorkflow, title: &str) -> i32 {
        workflow
            .states
            .iter()
            .find(|s| s.title == title)
            .and_then(|s| s.status_id)
            .unwrap()
    }

    #[test]
    fn template_takes_over_the_legacy_defaults_without_new_statuses() {
        let workflow = saved_default();
        let pairs: Vec<(&str, Option<i32>)> = workflow
            .states
            .iter()
            .map(|s| (s.title.as_str(), s.status_id))
            .collect();
        assert_eq!(
            pairs,
            vec![
                ("Draft", Some(1)),
                ("In review", Some(2)),
                ("Approved", Some(3)),
                ("Verified", Some(6)),
                ("Rejected", Some(4)),
                ("Obsolete", Some(5)),
            ]
        );
        assert!(
            workflow
                .transitions
                .iter()
                .all(|t| t.from_status_id.is_some())
        );
    }

    #[test]
    fn default_template_is_valid_and_has_no_warnings() {
        let issues = validate(&saved_default());
        assert!(issues.is_empty(), "{issues:?}");
    }

    #[test]
    fn template_creates_missing_states_and_keeps_custom_ones() {
        let existing = vec![
            ExistingStatus {
                status_id: 10,
                title: "Draft".into(),
                tag: "D".into(),
                description: String::new(),
                tag_color: None,
                is_system: false,
                requirement_count: 4,
            },
            ExistingStatus {
                status_id: 11,
                title: "Waiting for customer".into(),
                tag: "WFC".into(),
                description: String::new(),
                tag_color: None,
                is_system: false,
                requirement_count: 2,
            },
        ];
        let workflow = default_template(&existing);
        assert_eq!(workflow.states[0].status_id, Some(10));
        assert_eq!(workflow.states[1].key, "new:in_review");
        let custom = workflow.states.last().unwrap();
        assert_eq!(custom.title, "Waiting for customer");
        assert_eq!(custom.requirement_count, 2);
        let issues = validate(&workflow);
        assert!(can_save(&issues, true), "{issues:?}");
        assert!(
            issues
                .iter()
                .any(|i| i.code == "unreachable" && i.state_key.as_deref() == Some("11"))
        );
    }

    #[test]
    fn validation_rejects_broken_workflows() {
        let mut workflow = saved_default();
        workflow.states[1].is_initial = true;
        let issues = validate(&workflow);
        assert!(issues.iter().any(|i| i.code == "multiple_initial"));
        assert!(!can_save(&issues, false));

        let mut workflow = saved_default();
        workflow.states[0].approval_level = Some("approved".into());
        let codes: Vec<String> = validate(&workflow).into_iter().map(|i| i.code).collect();
        assert!(codes.contains(&"initial_preapproved".to_string()));

        let mut workflow = saved_default();
        workflow
            .transitions
            .retain(|t| !(t.kind == TransitionKind::Edit && t.from_key == "3"));
        let issues = validate(&workflow);
        assert!(
            issues
                .iter()
                .any(|i| i.code == "approved_state_without_edit_outcome")
        );
        assert!(can_save(&issues, false));
        assert!(!can_save(&issues, true));

        let mut workflow = saved_default();
        let obsolete = id_of(&workflow, "Obsolete").to_string();
        workflow.transitions.push(WorkflowTransition {
            id: None,
            from_key: obsolete.clone(),
            to_key: "1".into(),
            from_status_id: None,
            to_status_id: None,
            kind: TransitionKind::Move,
            label: String::new(),
            reviewers_only: false,
            requires_reason: false,
            position: 99,
        });
        assert!(
            validate(&workflow)
                .iter()
                .any(|i| i.code == "final_has_moves")
        );
    }

    #[test]
    fn several_edit_outcomes_need_named_change_kinds() {
        let mut workflow = saved_default();
        for transition in &mut workflow.transitions {
            if transition.kind == TransitionKind::Edit && transition.label == "Editorial" {
                transition.label = String::new();
            }
        }
        assert!(
            validate(&workflow)
                .iter()
                .any(|i| i.code == "edit_label_required")
        );
    }

    #[test]
    fn edits_resolve_by_change_kind() {
        let workflow = saved_default();
        let draft = id_of(&workflow, "Draft");
        let approved = id_of(&workflow, "Approved");
        let verified = id_of(&workflow, "Verified");
        let in_review = id_of(&workflow, "In review");

        assert_eq!(workflow.resolve_edit(draft, None), Ok(None));
        let edit = workflow.resolve_edit(approved, None).unwrap().unwrap();
        assert_eq!(edit.to_status_id, Some(in_review));
        assert_eq!(
            workflow.resolve_edit(verified, None),
            Err(EditResolveError::ChangeKindRequired {
                options: vec!["Substantive".into(), "Editorial".into()]
            })
        );
        let editorial = workflow
            .resolve_edit(verified, Some("editorial"))
            .unwrap()
            .unwrap();
        assert_eq!(editorial.to_status_id, Some(approved));
        assert!(editorial.reviewers_only && editorial.requires_reason);
        assert!(matches!(
            workflow.resolve_edit(verified, Some("typo")),
            Err(EditResolveError::UnknownChangeKind { .. })
        ));
    }

    #[test]
    fn approval_follows_the_target_state() {
        let workflow = saved_default();
        let approved = workflow.state_by_id(id_of(&workflow, "Approved")).unwrap();
        let obsolete = workflow.state_by_id(id_of(&workflow, "Obsolete")).unwrap();
        assert_eq!(
            approval_after_move(approved, ApprovalState::Draft),
            ApprovalState::Approved
        );
        assert_eq!(
            approval_after_move(obsolete, ApprovalState::Approved),
            ApprovalState::Approved
        );
        assert_eq!(approval_after_edit(obsolete), ApprovalState::Draft);
        assert!(raises_approval(
            ApprovalState::Draft,
            ApprovalState::Approved
        ));
        assert!(!raises_approval(
            ApprovalState::Approved,
            ApprovalState::Draft
        ));
    }

    #[test]
    fn moves_are_found_between_saved_states() {
        let workflow = saved_default();
        let draft = id_of(&workflow, "Draft");
        let in_review = id_of(&workflow, "In review");
        assert_eq!(
            workflow.find_move(draft, in_review).unwrap().label,
            "Submit"
        );
        assert!(workflow.find_move(in_review, in_review).is_none());
        let labels: Vec<&str> = workflow
            .moves_from(in_review)
            .iter()
            .map(|t| t.label.as_str())
            .collect();
        assert_eq!(labels, vec!["Approve", "Request changes", "Reject"]);
    }
}
