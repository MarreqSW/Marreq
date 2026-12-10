// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Marreq

//! Project-scoped data and sections for the specification report.

use std::collections::{HashMap, HashSet};

use crate::app::{AppState, DieselCachedRepo};
use crate::repository::{
    CustomFieldRepository, LookupRepository, RequirementVersionLinksRepository,
    RequirementsRepository, UseCasesRepository,
};
use crate::services::use_case_service::parse_document;
use crate::use_case_document::{
    BranchEnd, BranchKind, ElementKind, Outcome, UseCaseDocument, labels,
};

use super::ReportError;
use super::data::{ReportData, by_code};
use super::definition::ReportDefinition;
use super::model::{Block, Inline};
use super::sections::Ctx;

pub(super) const REQUIREMENTS: &str = "requirement_specifications";
pub(super) const USE_CASES: &str = "use_case_specifications";

#[derive(Debug, Clone, Default)]
pub(super) struct SpecificationData {
    pub use_cases: Vec<UseCaseSpec>,
    requirement_details: HashMap<i32, Vec<(String, String)>>,
}

#[derive(Debug, Clone)]
pub(super) struct UseCaseSpec {
    code: String,
    version: i32,
    approval: String,
    published: String,
    change_note: Option<String>,
    document: UseCaseDocument,
    references: Vec<String>,
}

pub(super) fn load(
    state: &AppState<DieselCachedRepo>,
    project_id: i32,
    def: &ReportDefinition,
    data: &ReportData,
) -> Result<SpecificationData, ReportError> {
    let mut result = SpecificationData::default();
    let include_requirements = def.includes_section(REQUIREMENTS);
    let include_use_cases = def.includes_section(USE_CASES);
    let repo = state.repo_read();

    let requirements: HashMap<_, _> = data.requirements.iter().map(|r| (r.id, r)).collect();
    let verifications: HashMap<_, _> = data.verifications.iter().map(|v| (v.id, v)).collect();
    if include_requirements {
        let applicability: HashMap<_, _> = repo
            .get_applicability_by_project(project_id)?
            .into_iter()
            .map(|item| (item.id, item.title))
            .collect();
        let links = repo.list_links_by_project(project_id, None, None, None)?;
        let target_ids: Vec<_> = links.iter().map(|link| link.target_version_id).collect();
        let targets = repo.requirement_ids_for_versions(&target_ids)?;
        let mut parents: HashMap<_, Vec<_>> = HashMap::new();
        for link in links {
            if let Some(parent) = targets
                .get(&link.target_version_id)
                .and_then(|id| requirements.get(id))
            {
                parents.entry(link.source_version_id).or_default().push((
                    link.link_type,
                    format_reference(parent.label(), link.rationale.as_deref(), false),
                ));
            }
        }
        let custom_fields: HashSet<_> = repo
            .list_custom_field_definitions_by_project(project_id)?
            .into_iter()
            .map(|field| field.id)
            .collect();
        for requirement in repo.get_requirements_by_project(project_id)? {
            let details = result
                .requirement_details
                .entry(requirement.id)
                .or_default();
            if let Some(value) = applicability.get(&requirement.applicability_id) {
                details.push(("Applicability".into(), value.clone()));
            }
            if let Some(value) = requirement.justification {
                details.push(("Rationale".into(), value));
            }
            if let Some(value) = requirement.deadline_date {
                details.push(("Deadline".into(), value.date().to_string()));
            }
            if let Some(version) = requirement.current_version_id {
                let mut relationships = parents.remove(&version).unwrap_or_default();
                if relationships.is_empty()
                    && let Some(parent) = requirement.parent_id.and_then(|id| requirements.get(&id))
                {
                    relationships.push(("Parent".into(), parent.label().into()));
                }
                relationships.sort();
                details.extend(relationships);
                for field in repo.get_custom_field_values_for_version(version)? {
                    if custom_fields.contains(&field.field_id)
                        && let Some(value) = field.value
                    {
                        details.push((field.label, value));
                    }
                }
            }
        }
        for link in &data.links {
            if let Some(details) = result.requirement_details.get_mut(&link.req_id)
                && let Some(verification) = verifications.get(&link.ver_id)
            {
                details.push((
                    "Verification".into(),
                    format_reference(
                        verification.label(),
                        link.suspect_reason.as_deref(),
                        link.suspect,
                    ),
                ));
            }
        }
    }

    let mut cases = repo.list_use_cases_by_project(project_id)?;
    by_code(&mut cases, |case| &case.reference_code);
    let mut versions: HashMap<_, _> = repo
        .list_current_use_case_versions(project_id)?
        .into_iter()
        .map(|version| (version.id, version))
        .collect();
    let mut links_by_case: HashMap<_, Vec<_>> = HashMap::new();
    for link in repo.list_use_case_links_by_project(project_id)? {
        links_by_case
            .entry(link.use_case_id)
            .or_default()
            .push(link);
    }
    for case in cases {
        let Some(version) = case.current_version_id.and_then(|id| versions.remove(&id)) else {
            // The specification reports published content only.
            continue;
        };
        if version.use_case_id != case.id {
            continue;
        }
        let mut links = links_by_case.remove(&case.id).unwrap_or_default();
        if !include_use_cases
            && !links.iter().any(|link| {
                link.requirement_id
                    .is_some_and(|id| requirements.contains_key(&id))
            })
        {
            continue;
        }
        let document = parse_document(&version.document).map_err(|error| {
            ReportError::Render(format!(
                "Invalid published use case {}: {error:?}",
                case.reference_code
            ))
        })?;
        let labels = labels(&document);
        let mut references = Vec::new();
        links.sort_by_key(|link| link.id);
        for link in links {
            let element = match link.element_id.as_ref() {
                Some(id) => match labels.get(id) {
                    Some(label) => {
                        let kind = match ElementKind::of(id) {
                            Some(ElementKind::Step) => "step",
                            Some(ElementKind::Branch) => "branch",
                            Some(ElementKind::Precondition) => "precondition",
                            Some(ElementKind::Postcondition) => "postcondition",
                            None => continue,
                        };
                        format!(" · {kind} {label}")
                    }
                    None => continue,
                },
                None => String::new(),
            };
            let reference = |target: &str| {
                format_reference(
                    &format!("{target}{element}"),
                    link.rationale.as_deref(),
                    link.suspect,
                )
            };
            if let Some(requirement) = link.requirement_id.and_then(|id| requirements.get(&id)) {
                if let Some(details) = result.requirement_details.get_mut(&requirement.id) {
                    details.push(("Use case".into(), reference(&case.reference_code)));
                }
                references.push(reference(&format!("Requirement {}", requirement.label())));
            }
            if let Some(verification) = link.verification_id.and_then(|id| verifications.get(&id)) {
                references.push(reference(&format!("Verification {}", verification.label())));
            }
        }
        if include_use_cases {
            result.use_cases.push(UseCaseSpec {
                code: case.reference_code,
                version: version.version_number,
                approval: version.approval_state,
                published: version.created_at.date().to_string(),
                change_note: version.change_note,
                document,
                references,
            });
        }
    }
    Ok(result)
}

fn format_reference(target: &str, note: Option<&str>, suspect: bool) -> String {
    let state = if suspect { " (suspect)" } else { "" };
    match note.filter(|note| !note.trim().is_empty()) {
        Some(note) => format!("{target}{state} — {note}"),
        None => format!("{target}{state}"),
    }
}

fn flow_heading(title: impl Into<String>) -> Block {
    Block::Heading {
        level: 3,
        number: String::new(),
        text: title.into(),
        outlined: false,
    }
}

fn field(label: &str, value: &str) -> Block {
    Block::para(vec![
        Inline::bold(format!("{label}: ")),
        Inline::text(value),
    ])
}

pub(super) fn requirements(ctx: &mut Ctx<'_>) -> Vec<Block> {
    let mut blocks = vec![ctx.heading(1, "Requirement specifications")];
    if ctx.data.requirements.is_empty() {
        blocks.push(Block::text("No requirements in this project."));
    }
    for requirement in &ctx.data.requirements {
        let title = if requirement.code.is_empty() {
            requirement.title.clone()
        } else {
            format!("{} — {}", requirement.code, requirement.title)
        };
        blocks.push(ctx.heading(2, &title));
        if !requirement.text.trim().is_empty() {
            blocks.push(Block::text(&requirement.text));
        }
        blocks.extend([
            field("Category", &requirement.category),
            field("Status", &requirement.status),
            field("Approval", &requirement.approval_state),
            field("Author", &requirement.author),
            field("Reviewer", &requirement.reviewer),
        ]);
        if let Some(details) = ctx
            .data
            .specification
            .requirement_details
            .get(&requirement.id)
        {
            blocks.extend(details.iter().map(|(label, value)| field(label, value)));
        }
    }
    blocks
}

pub(super) fn use_cases(ctx: &mut Ctx<'_>) -> Vec<Block> {
    let mut blocks = vec![ctx.heading(1, "Use case specifications")];
    if ctx.data.specification.use_cases.is_empty() {
        blocks.push(Block::text("No published use cases in this project."));
    }
    for case in &ctx.data.specification.use_cases {
        let doc = &case.document;
        blocks.push(ctx.heading(2, &format!("{} — {}", case.code, doc.title)));
        blocks.extend([
            field("Version", &case.version.to_string()),
            field("Approval", &case.approval),
            field("Published", &case.published),
        ]);
        if let Some(note) = &case.change_note {
            blocks.push(field("Change note", note));
        }
        if let Some(summary) = &doc.summary {
            blocks.push(Block::text(summary));
        }
        if let Some(actor) = &doc.primary_actor {
            blocks.push(field("Primary actor", actor));
        }
        if !doc.secondary_actors.is_empty() {
            blocks.push(field("Secondary actors", &doc.secondary_actors.join(", ")));
        }

        let labels = labels(doc);
        let label = |id: &str| labels.get(id).map_or("?", String::as_str);
        for (title, items) in [
            ("Preconditions", &doc.preconditions),
            ("Main flow", &doc.main),
        ] {
            if !items.is_empty() {
                blocks.push(flow_heading(title));
                blocks.extend(items.iter().map(|item| field(label(&item.id), &item.text)));
            }
        }
        for branch in &doc.branches {
            let kind = match branch.kind {
                BranchKind::Alternative => "Alternative flow",
                BranchKind::Exception => "Exception flow",
            };
            blocks.push(flow_heading(format!(
                "{kind} {}: {}",
                label(&branch.id),
                branch.title
            )));
            blocks.push(field("Branches from", label(&branch.from_step)));
            blocks.extend(
                branch
                    .steps
                    .iter()
                    .map(|step| field(label(&step.id), &step.text)),
            );
            let destination = match &branch.end {
                BranchEnd::Rejoin { step } => format!("Continues at step {}", label(step)),
                BranchEnd::End {
                    outcome: Outcome::Success,
                } => "Use case ends successfully".into(),
                BranchEnd::End {
                    outcome: Outcome::Failure,
                } => "Use case ends in failure".into(),
            };
            blocks.push(Block::text(destination));
        }
        if !doc.postconditions.is_empty() {
            blocks.push(flow_heading("Postconditions"));
            blocks.extend(
                doc.postconditions
                    .iter()
                    .map(|item| field(label(&item.id), &item.text)),
            );
        }
        blocks.extend(
            case.references
                .iter()
                .map(|reference| field("Traceability", reference)),
        );
    }
    blocks
}
