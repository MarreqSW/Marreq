// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Marreq

//! Service providing requirement related operations.
//!
//! The service is intentionally lightweight and wraps repository calls with
//! validation and logging so that route handlers can remain focused on HTTP
//! concerns.
//!
//! When semantic search is enabled, requirements are automatically queued for
//! embedding generation on create/update operations.

use crate::app::{AppState, DieselCachedRepo};
use crate::logger::Loggable;
use crate::models::{
    ActionType, CustomFieldValueInput, EntityType, NewRequirement, NewRequirementVersionLink,
    Requirement, RequirementVersion, RequirementVersionLink, User, Verification,
};
use crate::permissions::{Permission, require_member_or_actor};
use crate::repository::errors::RepoError;
use crate::repository::{
    CustomFieldRepository, LookupRepository, MatrixRepository, RequirementUpdateGuard,
    RequirementVersionLinksRepository, RequirementsRepository, VerificationsRepository,
};
use crate::services::semantic_search::{IndexingService, SemanticSearchConfig};
use crate::services::{AuditLog, log_change};
use crate::validation::{
    require_same_project, sanitize_optional_string, sanitize_string, validate_requirement,
};
use serde::Serialize;

/// Wrapper used when logging requirement updates so that verification method IDs
/// and parent requirement ids (from version links) are included in old_values/new_values.
#[derive(Serialize)]
struct RequirementWithVerification<'a> {
    #[serde(flatten)]
    requirement: &'a Requirement,
    verification_method_ids: Vec<i32>,
    /// Parent requirement ids from requirement_version_links (for changelog "Parents" list).
    #[serde(skip_serializing_if = "Option::is_none")]
    parent_requirement_ids: Option<Vec<i32>>,
}

fn link_values(link: &RequirementVersionLink) -> serde_json::Value {
    serde_json::json!({
        "link_id": link.id,
        "link_type": link.link_type,
        "source_version_id": link.source_version_id,
        "target_version_id": link.target_version_id,
        "rationale": link.rationale,
    })
}

impl Loggable for RequirementWithVerification<'_> {
    fn entity_type() -> EntityType {
        EntityType::Requirement
    }
    fn id(&self) -> i32 {
        self.requirement.id
    }
    fn project_id(&self) -> Option<i32> {
        Some(self.requirement.project_id)
    }
    fn display_name(&self) -> String {
        self.requirement.reference_code.clone()
    }
}

/// Allowed requirement version link types (typed traceability).
pub const REQUIREMENT_VERSION_LINK_TYPES: &[&str] = &[
    "DERIVES_FROM",
    "REFINES",
    "SATISFIES",
    "DEPENDS_ON",
    "RELATES_TO",
];

fn validate_link_type(link_type: &str) -> Result<(), RepoError> {
    if REQUIREMENT_VERSION_LINK_TYPES.contains(&link_type) {
        Ok(())
    } else {
        Err(RepoError::BadInput(format!(
            "invalid link_type: '{}'; allowed: {:?}",
            link_type, REQUIREMENT_VERSION_LINK_TYPES
        )))
    }
}

/// High level operations for requirements backed by the shared [`AppState`].
pub struct RequirementService<'a> {
    state: &'a AppState<DieselCachedRepo>,
}

impl<'a> RequirementService<'a> {
    /// Create a new service instance bound to the provided application state.
    pub fn new(state: &'a AppState<DieselCachedRepo>) -> Self {
        Self { state }
    }

    fn require_write_access(&self, actor: &User, project_id: i32) -> Result<(), RepoError> {
        crate::authorization::require_project_permission_for_service(
            &*self.repo_read(),
            actor,
            project_id,
            Permission::EditRequirements,
        )
    }

    /// Retrieve all requirements (with custom fields attached).
    pub fn list_all(&self) -> Result<Vec<Requirement>, RepoError> {
        let mut reqs = self.repo_read().get_requirements_all()?;
        for r in &mut reqs {
            let _ = self.attach_custom_fields(r);
        }
        Ok(reqs)
    }

    /// Set `parent_id` from the first upstream requirement_version_link when the DB column is unset.
    pub fn enrich_parent_id_from_version_links(&self, requirement: &mut Requirement) {
        if requirement.parent_id.is_some() {
            return;
        }
        if let Some(vid) = requirement.current_version_id {
            let parents = self.get_parent_requirement_ids_for_version(vid);
            if let Some(&first) = parents.first() {
                requirement.parent_id = Some(first);
            }
        }
    }

    /// Retrieve requirements scoped to a project (with custom fields attached).
    pub fn list_by_project(&self, project_id: i32) -> Result<Vec<Requirement>, RepoError> {
        let mut reqs = self.repo_read().get_requirements_by_project(project_id)?;
        for r in &mut reqs {
            self.enrich_parent_id_from_version_links(r);
            let _ = self.attach_custom_fields(r);
        }
        Ok(reqs)
    }

    pub fn list_by_project_filtered(
        &self,
        project_id: i32,
        status_filter: Option<i32>,
        verification_filter: Option<i32>,
        category_filter: Option<i32>,
        applicability_filter: Option<i32>,
    ) -> Result<Vec<Requirement>, RepoError> {
        let reqs = self.list_by_project(project_id)?;
        let verification_requirement_ids = match verification_filter {
            Some(vid) => self
                .repo_read()
                .get_requirement_ids_by_verification_method(vid)
                .ok()
                .unwrap_or_default(),
            None => vec![],
        };
        Ok(Self::filter(
            reqs,
            status_filter,
            verification_filter,
            &verification_requirement_ids,
            category_filter,
            applicability_filter,
        ))
    }

    /// List requirements by project with optional approval_state and has_tests filters (for MCP / project-scoped API).
    pub fn list_by_project_with_approval_and_tests(
        &self,
        project_id: i32,
        approval_state: Option<&str>,
        has_tests: Option<bool>,
    ) -> Result<Vec<Requirement>, RepoError> {
        let mut reqs = self.list_by_project(project_id)?;

        if let Some(state) = approval_state {
            let state_lower = state.to_lowercase();
            reqs.retain(|r| r.approval_state.to_lowercase() == state_lower);
        }

        if let Some(has_tests_filter) = has_tests {
            let links = self.repo_read().get_matrix_by_project(project_id)?;
            let req_ids_with_tests: std::collections::HashSet<i32> =
                links.into_iter().map(|m| m.req_id).collect();
            if has_tests_filter {
                reqs.retain(|r| req_ids_with_tests.contains(&r.id));
            } else {
                reqs.retain(|r| !req_ids_with_tests.contains(&r.id));
            }
        }

        Ok(reqs)
    }

    /// Paginated filtered list; loads only one page from the database (with custom fields attached).
    #[allow(clippy::too_many_arguments)]
    pub fn list_by_project_filtered_paginated(
        &self,
        project_id: i32,
        status_filter: Option<i32>,
        verification_filter: Option<i32>,
        category_filter: Option<i32>,
        applicability_filter: Option<i32>,
        custom_field_filters: Option<&[(i32, String)]>,
        limit: i64,
        offset: i64,
    ) -> Result<Vec<Requirement>, RepoError> {
        let mut reqs = self
            .repo_read()
            .get_requirements_by_project_filtered_paginated(
                project_id,
                status_filter,
                verification_filter,
                category_filter,
                applicability_filter,
                custom_field_filters,
                limit,
                offset,
            )?;
        for r in &mut reqs {
            self.enrich_parent_id_from_version_links(r);
            let _ = self.attach_custom_fields(r);
        }
        Ok(reqs)
    }

    /// Retrieve a single requirement by identifier (with custom fields attached).
    pub fn get_by_id(&self, id: i32) -> Result<Requirement, RepoError> {
        let mut req = self.repo_read().get_requirement_by_id(id)?;
        self.enrich_parent_id_from_version_links(&mut req);
        self.attach_custom_fields(&mut req)?;
        Ok(req)
    }

    /// Read the current pointer and approval from storage before preparing a write.
    pub(crate) fn get_current_for_update(&self, id: i32) -> Result<Requirement, RepoError> {
        self.repo_read().inner_repo().get_requirement_by_id(id)
    }

    /// List all versions for a requirement (newest first).
    pub fn list_versions(&self, requirement_id: i32) -> Result<Vec<RequirementVersion>, RepoError> {
        self.repo_read().list_requirement_versions(requirement_id)
    }

    /// Fetch a single version by id.
    pub fn get_version_by_id(&self, version_id: i32) -> Result<RequirementVersion, RepoError> {
        self.repo_read().get_requirement_version_by_id(version_id)
    }

    /// Custom field values stored on a specific requirement version.
    pub fn custom_fields_for_version(
        &self,
        version_id: i32,
    ) -> Result<Vec<crate::models::CustomFieldValueDisplay>, RepoError> {
        self.repo_read()
            .get_custom_field_values_for_version(version_id)
    }

    /// Verification method IDs linked to a specific requirement version.
    pub fn verification_method_ids_for_version(
        &self,
        version_id: i32,
    ) -> Result<Vec<i32>, RepoError> {
        self.repo_read()
            .get_verification_method_ids_for_version(version_id)
    }

    /// Verification method IDs linked to this requirement.
    pub fn get_verification_method_ids(&self, requirement_id: i32) -> Result<Vec<i32>, RepoError> {
        self.repo_read()
            .get_verification_method_ids_for_requirement(requirement_id)
    }

    pub fn get_by_parent_id(&self, parent_id: i32) -> Result<Vec<Requirement>, RepoError> {
        let repo = self.repo_read();
        let parent = repo.get_requirement_by_id(parent_id).ok();
        let parent_version_id = parent.and_then(|p| p.current_version_id);
        if let Some(tvid) = parent_version_id {
            let links = repo.list_links_by_target_version(tvid)?;
            if !links.is_empty() {
                let mut children = Vec::new();
                for link in links {
                    if let Ok(ver) = repo.get_requirement_version_by_id(link.source_version_id)
                        && let Ok(req) = repo.get_requirement_by_id(ver.requirement_id)
                    {
                        children.push(req);
                    }
                }
                drop(repo);
                let mut out: Vec<Requirement> = children.into_iter().collect();
                for r in &mut out {
                    let _ = self.attach_custom_fields(r);
                }
                return Ok(out);
            }
        }
        Ok(vec![])
    }

    /// Child requirements of a requirement in the same project (for trace_down).
    pub fn get_children_by_parent_and_project(
        &self,
        project_id: i32,
        parent_id: i32,
    ) -> Result<Vec<Requirement>, RepoError> {
        let repo = self.repo_read();
        let parent = repo.get_requirement_by_id(parent_id).ok();
        let parent_version_id = parent.and_then(|p| p.current_version_id);
        if let Some(tvid) = parent_version_id {
            let links = repo.list_links_by_target_version(tvid)?;
            if !links.is_empty() {
                let mut child_req_ids = Vec::new();
                for link in links {
                    if let Ok(ver) = repo.get_requirement_version_by_id(link.source_version_id) {
                        child_req_ids.push(ver.requirement_id);
                    }
                }
                drop(repo);
                let mut reqs = self.list_by_project(project_id)?;
                reqs.retain(|r| child_req_ids.contains(&r.id));
                return Ok(reqs);
            }
        }
        Ok(vec![])
    }

    /// Parent links for a requirement version (source_version_id = this version).
    pub fn get_parent_links_for_version(
        &self,
        version_id: i32,
    ) -> Result<Vec<RequirementVersionLink>, RepoError> {
        self.repo_read().list_links_by_source_version(version_id)
    }

    /// Child links for a requirement version (target_version_id = this version).
    pub fn get_child_links_for_version(
        &self,
        version_id: i32,
    ) -> Result<Vec<RequirementVersionLink>, RepoError> {
        self.repo_read().list_links_by_target_version(version_id)
    }

    /// Parent requirement ids for a version (from parent links). Used for changelog and list view.
    pub fn get_parent_requirement_ids_for_version(&self, version_id: i32) -> Vec<i32> {
        let links = match self.get_parent_links_for_version(version_id) {
            Ok(l) => l,
            Err(_) => return vec![],
        };
        let repo = self.repo_read();
        let mut ids: Vec<i32> = links
            .into_iter()
            .filter_map(|link| {
                repo.get_requirement_version_by_id(link.target_version_id)
                    .ok()
            })
            .map(|v| v.requirement_id)
            .collect();
        ids.sort_unstable();
        ids.dedup();
        ids
    }

    /// Create a requirement version link. Validates link_type and rejects if it would create a cycle.
    #[allow(clippy::too_many_arguments)]
    pub fn create_requirement_version_link(
        &self,
        actor: &User,
        source_version_id: i32,
        target_version_id: i32,
        link_type: &str,
        project_id: i32,
        rationale: Option<String>,
        metadata: Option<serde_json::Value>,
    ) -> Result<RequirementVersionLink, RepoError> {
        validate_link_type(link_type)?;
        if source_version_id == target_version_id {
            return Err(RepoError::BadInput(
                "source_version_id and target_version_id must differ".into(),
            ));
        }
        let repo = self.repo_read();
        let source_ver = repo.get_requirement_version_by_id(source_version_id)?;
        let target_ver = repo.get_requirement_version_by_id(target_version_id)?;
        let source_req = repo.get_requirement_by_id(source_ver.requirement_id)?;
        let target_req = repo.get_requirement_by_id(target_ver.requirement_id)?;
        // Both versions must belong to the same project, and that project must match project_id.
        if source_req.project_id != project_id {
            return Err(RepoError::CrossProjectViolation(format!(
                "source version {} belongs to project {} but link declares project_id={}",
                source_version_id, source_req.project_id, project_id
            )));
        }
        if target_req.project_id != project_id {
            return Err(RepoError::CrossProjectViolation(format!(
                "target version {} belongs to project {} but link declares project_id={}",
                target_version_id, target_req.project_id, project_id
            )));
        }
        if source_req.project_id != target_req.project_id {
            return Err(RepoError::CrossProjectViolation(format!(
                "source version {} (project {}) and target version {} (project {}) are in different projects",
                source_version_id, source_req.project_id, target_version_id, target_req.project_id
            )));
        }
        let project_id_for_list = project_id;
        if Self::would_create_cycle(
            &repo,
            source_version_id,
            target_version_id,
            project_id_for_list,
        )? {
            return Err(RepoError::BadInput(
                "creating this link would introduce a cycle in requirement version links".into(),
            ));
        }
        drop(repo);
        let new_link = NewRequirementVersionLink {
            source_version_id,
            target_version_id,
            link_type: link_type.to_string(),
            rationale,
            project_id,
            metadata,
        };
        let mut repo = self.repo_write();
        let link = repo.insert_requirement_version_link(&new_link)?;
        log_change(
            &mut *repo,
            actor,
            ActionType::Update,
            (
                EntityType::Requirement,
                source_req.id,
                Some(link.project_id),
            ),
            format!(
                "Link {} from {} to {} added",
                link.link_type, source_req.reference_code, target_req.reference_code
            ),
            None,
            Some(link_values(&link)),
        );
        Ok(link)
    }

    fn build_parent_link_rows(
        &self,
        source_version_id: i32,
        project_id: i32,
        parent_links: Option<&[(i32, String, Option<String>)]>,
    ) -> Result<Vec<NewRequirementVersionLink>, RepoError> {
        let Some(parent_links) = parent_links else {
            return Ok(Vec::new());
        };
        let repo = self.repo_read();
        let mut rows = Vec::with_capacity(parent_links.len());
        for (target_version_id, link_type, rationale) in parent_links {
            validate_link_type(link_type)?;
            if source_version_id != 0 && source_version_id == *target_version_id {
                return Err(RepoError::BadInput(
                    "source_version_id and target_version_id must differ".into(),
                ));
            }
            let target_ver = repo.get_requirement_version_by_id(*target_version_id)?;
            let target_req = repo.get_requirement_by_id(target_ver.requirement_id)?;
            if target_req.project_id != project_id {
                return Err(RepoError::CrossProjectViolation(format!(
                    "target version {} belongs to project {} but link declares project_id={}",
                    target_version_id, target_req.project_id, project_id
                )));
            }
            rows.push(NewRequirementVersionLink {
                source_version_id,
                target_version_id: *target_version_id,
                link_type: link_type.clone(),
                rationale: rationale.clone(),
                project_id,
                metadata: None,
            });
        }
        Ok(rows)
    }

    /// Delete a requirement version link by id. Returns NotFound if link not in project.
    pub fn delete_requirement_version_link(
        &self,
        actor: &User,
        project_id: i32,
        link_id: i32,
    ) -> Result<RequirementVersionLink, RepoError> {
        let repo = self.repo_read();
        let link = repo.get_requirement_version_link_by_id(link_id)?;
        if link.project_id != project_id {
            return Err(RepoError::NotFound);
        }
        drop(repo);
        let mut repo = self.repo_write();
        let link = repo.delete_requirement_version_link(link_id)?;
        let requirement = |version_id: i32| {
            let version = repo.get_requirement_version_by_id(version_id)?;
            repo.get_requirement_by_id(version.requirement_id)
        };
        // A version that is gone leaves no requirement to record the change on.
        if let Ok(source) = requirement(link.source_version_id) {
            let target = requirement(link.target_version_id)
                .map(|r| r.reference_code)
                .unwrap_or_else(|_| format!("version {}", link.target_version_id));
            log_change(
                &mut *repo,
                actor,
                ActionType::Update,
                (EntityType::Requirement, source.id, Some(link.project_id)),
                format!(
                    "Link {} from {} to {target} removed",
                    link.link_type, source.reference_code
                ),
                Some(link_values(&link)),
                None,
            );
        }
        Ok(link)
    }

    /// Returns true if adding edge (source_version_id -> target_version_id) would create a cycle,
    /// i.e. the target already reaches the source by following links forwards (each version's
    /// own targets). A self-link counts as a cycle. Parallel links of another type and
    /// transitive shortcuts (source already reaches target) are not cycles.
    fn would_create_cycle(
        repo: &DieselCachedRepo,
        source_version_id: i32,
        target_version_id: i32,
        project_id: i32,
    ) -> Result<bool, RepoError> {
        let all_links = repo.list_links_by_project(project_id, None, None, None)?;
        let mut by_source: std::collections::HashMap<i32, Vec<i32>> =
            std::collections::HashMap::new();
        for link in &all_links {
            by_source
                .entry(link.source_version_id)
                .or_default()
                .push(link.target_version_id);
        }
        let mut visited = std::collections::HashSet::new();
        let mut stack = vec![target_version_id];
        while let Some(v) = stack.pop() {
            if v == source_version_id {
                return Ok(true);
            }
            if !visited.insert(v) {
                continue;
            }
            if let Some(targets) = by_source.get(&v) {
                stack.extend(targets.iter().copied());
            }
        }
        Ok(false)
    }

    pub fn get_linked_verifications(&self, id: i32) -> Result<Vec<Verification>, RepoError> {
        self.repo_read().get_verifications_for_requirement(id)
    }

    /// Resolve a verification method ID to its title (for display).
    pub fn get_verification_method_title(&self, id: i32) -> Option<String> {
        self.repo_read()
            .get_verification_method_by_id(id)
            .ok()
            .map(|m| m.title)
    }

    /// Verifications linked to the requirement that are currently marked suspect (impacted by requirement changes).
    pub fn get_impacted_verifications(
        &self,
        requirement_id: i32,
    ) -> Result<Vec<Verification>, RepoError> {
        self.repo_read()
            .get_impacted_verifications_for_requirement(requirement_id)
    }

    /// Create a new requirement entry and log the action.
    ///
    /// If semantic search is enabled, the requirement is queued for embedding generation.
    /// `verification_method_ids` are written to the requirement–verification junction table.
    /// Optional `custom_fields` are stored for the new version.
    pub fn create(
        &self,
        actor: &User,
        payload: NewRequirement,
        verification_method_ids: &[i32],
        custom_fields: Option<&[CustomFieldValueInput]>,
        parent_links: Option<Vec<(i32, String, Option<String>)>>,
    ) -> Result<i32, RepoError> {
        self.create_with_idempotency(
            actor,
            payload,
            verification_method_ids,
            custom_fields,
            parent_links,
            None,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn create_with_idempotency(
        &self,
        actor: &User,
        mut payload: NewRequirement,
        verification_method_ids: &[i32],
        custom_fields: Option<&[CustomFieldValueInput]>,
        parent_links: Option<Vec<(i32, String, Option<String>)>>,
        mcp_idempotency_identity: Option<&str>,
    ) -> Result<i32, RepoError> {
        self.require_write_access(actor, payload.project_id)?;
        self.prepare_payload(&mut payload)?;
        self.require_references_in_project(actor, &payload, None)?;

        let project_id = payload.project_id;
        let parent_link_rows =
            self.build_parent_link_rows(0, project_id, parent_links.as_deref())?;
        let id = {
            let mut repo = self.repo_write();
            repo.create_requirement_atomic(
                &payload,
                verification_method_ids,
                custom_fields,
                &parent_link_rows,
                actor.id,
                mcp_idempotency_identity,
            )?
        };

        self.audit_created(actor, id, &payload);
        self.queue_for_indexing(id, project_id);

        if let Ok(req) = self.get_by_id(id) {
            let ns = super::NotificationService::new(self.state);
            ns.notify_project_event(actor, project_id, "requirement_created", &req);
        }

        Ok(id)
    }

    /// Update an existing requirement entry and log the change.
    ///
    /// If semantic search is enabled, the requirement is queued for re-embedding.
    /// `verification_method_ids` replace the requirement's verification methods.
    /// Optional `custom_fields` replace the current version's custom field values.
    /// `parent_links`: if provided, replaces all parent links for the current version with
    /// the given list of (target_version_id, link_type). Applied before logging so changelog shows the new list.
    pub fn update(
        &self,
        actor: &User,
        id: i32,
        payload: NewRequirement,
        verification_method_ids: &[i32],
        custom_fields: Option<&[CustomFieldValueInput]>,
        parent_links: Option<Vec<(i32, String, Option<String>)>>,
    ) -> Result<Requirement, RepoError> {
        self.update_checked(
            actor,
            id,
            payload,
            verification_method_ids,
            custom_fields,
            parent_links,
            None,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn update_checked(
        &self,
        actor: &User,
        id: i32,
        mut payload: NewRequirement,
        verification_method_ids: &[i32],
        custom_fields: Option<&[CustomFieldValueInput]>,
        parent_links: Option<Vec<(i32, String, Option<String>)>>,
        guard: Option<&RequirementUpdateGuard>,
    ) -> Result<Requirement, RepoError> {
        let mut before = self.get_current_for_update(id)?;
        self.require_write_access(actor, before.project_id)?;
        if payload.project_id != before.project_id {
            return Err(RepoError::CrossProjectViolation(
                "requirement project cannot be changed".into(),
            ));
        }
        let snapshot = RequirementUpdateGuard {
            version_id: before.current_version_id,
            approval_state: None,
            new_version_approval: None,
        };
        let guard = guard.unwrap_or(&snapshot);
        guard.check(before.current_version_id, &before.approval_state)?;
        self.enrich_parent_id_from_version_links(&mut before);
        self.attach_custom_fields(&mut before)?;
        self.prepare_payload(&mut payload)?;
        self.require_references_in_project(actor, &payload, Some(&before))?;
        payload.id = Some(id);
        let before_verification_ids = self.get_verification_method_ids(id)?;

        let parent_link_rows =
            self.build_parent_link_rows(0, payload.project_id, parent_links.as_deref())?;

        let after = {
            let mut repo = self.repo_write();
            repo.update_requirement_atomic(
                id,
                &payload,
                verification_method_ids,
                custom_fields,
                parent_links.as_ref().map(|_| parent_link_rows.as_slice()),
                "Requirement updated",
                actor.id,
                Some(guard),
            )?
        };
        let after_verification_ids = verification_method_ids.to_vec();
        let before_parent_ids: Vec<i32> = before
            .current_version_id
            .map(|vid| self.get_parent_requirement_ids_for_version(vid))
            .unwrap_or_default();
        let after_parent_ids: Vec<i32> = after
            .current_version_id
            .map(|vid| self.get_parent_requirement_ids_for_version(vid))
            .unwrap_or_default();
        self.audit_updated(
            actor,
            &RequirementWithVerification {
                requirement: &before,
                verification_method_ids: before_verification_ids,
                parent_requirement_ids: Some(before_parent_ids),
            },
            &RequirementWithVerification {
                requirement: &after,
                verification_method_ids: after_verification_ids,
                parent_requirement_ids: Some(after_parent_ids),
            },
        );
        self.queue_for_indexing(id, after.project_id);

        {
            let ns = super::NotificationService::new(self.state);
            if before.reviewer_id != after.reviewer_id {
                ns.notify_review_assigned(actor, &after, after.reviewer_id);
            }
            ns.notify_project_event(actor, after.project_id, "requirement_updated", &after);
        }

        Ok(after)
    }

    /// Delete an requirement entry and log the removal.
    pub fn delete(&self, actor: &User, id: i32) -> Result<Requirement, RepoError> {
        let existing = self.get_by_id(id)?;
        self.require_write_access(actor, existing.project_id)?;
        let removed = {
            let mut repo = self.repo_write();
            repo.delete_requirement(id)?
        };
        let _ = super::attachment_service::on_entity_deleted(
            self.state,
            removed.project_id,
            super::attachment_service::AttachmentEntity::Requirement,
            removed.id,
        );

        self.audit_deleted(actor, &removed);

        {
            let ns = super::NotificationService::new(self.state);
            ns.notify_project_event(actor, removed.project_id, "requirement_deleted", &removed);
        }

        Ok(removed)
    }

    fn filter(
        requirements: Vec<Requirement>,
        status_filter: Option<i32>,
        verification_filter: Option<i32>,
        verification_requirement_ids: &[i32],
        category_filter: Option<i32>,
        applicability_filter: Option<i32>,
    ) -> Vec<Requirement> {
        let mut filtered_requirements: Vec<Requirement> = requirements
            .into_iter()
            .filter(|req| {
                let status_match = status_filter.is_none_or(|status_id| req.status_id == status_id);
                let verification_match = verification_filter
                    .is_none_or(|_| verification_requirement_ids.contains(&req.id));
                let category_match =
                    category_filter.is_none_or(|category_id| req.category_id == category_id);
                let applicability_match = applicability_filter
                    .is_none_or(|applicability_id| req.applicability_id == applicability_id);
                status_match && verification_match && category_match && applicability_match
            })
            .collect();

        filtered_requirements.sort_by(|a, b| {
            match (a.reference_code.is_empty(), b.reference_code.is_empty()) {
                (false, false) => a.reference_code.cmp(&b.reference_code),
                (false, true) => std::cmp::Ordering::Less,
                (true, false) => std::cmp::Ordering::Greater,
                (true, true) => a.id.cmp(&b.id),
            }
        });

        filtered_requirements
    }

    fn repo_read(&self) -> std::sync::RwLockReadGuard<'_, DieselCachedRepo> {
        self.state.repo.read().expect("repo lock poisoned")
    }

    fn repo_write(&self) -> std::sync::RwLockWriteGuard<'_, DieselCachedRepo> {
        self.state.repo.write().expect("repo lock poisoned")
    }

    fn attach_custom_fields(&self, requirement: &mut Requirement) -> Result<(), RepoError> {
        let Some(version_id) = requirement.current_version_id else {
            requirement.custom_fields = Some(Vec::new());
            return Ok(());
        };
        let values = self
            .repo_read()
            .get_custom_field_values_for_version(version_id)?;
        requirement.custom_fields = if values.is_empty() {
            None
        } else {
            Some(values)
        };
        Ok(())
    }

    /// Reject a category, status or applicability of another project, and an
    /// author or reviewer who is not a member (nor the actor). On update
    /// only the values that change are checked, so older rows can still be edited.
    fn require_references_in_project(
        &self,
        actor: &User,
        new: &NewRequirement,
        before: Option<&Requirement>,
    ) -> Result<(), RepoError> {
        let repo = self.repo_read();
        if before.is_none_or(|b| b.category_id != new.category_id) {
            let found = repo.get_category_by_id(new.category_id);
            require_same_project(found.map(|c| c.project_id), new.project_id, "category_id")?;
        }
        if before.is_none_or(|b| b.status_id != new.status_id) {
            let found = repo.get_requirement_status_by_id(new.status_id);
            require_same_project(found.map(|s| s.project_id), new.project_id, "status_id")?;
        }
        if before.is_none_or(|b| b.applicability_id != new.applicability_id) {
            let found = repo.get_applicability_by_id(new.applicability_id);
            require_same_project(
                found.map(|a| a.project_id),
                new.project_id,
                "applicability_id",
            )?;
        }
        if before.is_none_or(|b| b.author_id != new.author_id) {
            require_member_or_actor(&*repo, actor, new.project_id, new.author_id, "author_id")?;
        }
        if before.is_none_or(|b| b.reviewer_id != new.reviewer_id) {
            require_member_or_actor(
                &*repo,
                actor,
                new.project_id,
                new.reviewer_id,
                "reviewer_id",
            )?;
        }
        Ok(())
    }

    fn prepare_payload(&self, payload: &mut NewRequirement) -> Result<(), RepoError> {
        sanitize_string(&mut payload.title);
        sanitize_string(&mut payload.description);
        sanitize_string(&mut payload.reference_code);
        sanitize_optional_string(&mut payload.justification);

        validate_requirement(payload).map_err(|err| RepoError::BadInput(err.to_string()))
    }

    /// Queue a requirement for semantic search indexing if enabled.
    ///
    /// This is a best-effort operation; failures are logged but don't affect
    /// the main CRUD operation.
    fn queue_for_indexing(&self, requirement_id: i32, project_id: i32) {
        let config = SemanticSearchConfig::global();
        if !config.embeddings_enabled {
            return;
        }

        let indexing_service = IndexingService::new(self.state);
        if let Err(_e) = indexing_service.queue_for_indexing(requirement_id, project_id) {
            #[cfg(debug_assertions)]
            eprintln!(
                "Failed to queue requirement {} for indexing: {}",
                requirement_id, _e
            );
        }
    }
}

impl AuditLog for RequirementService<'_> {
    fn app_state(&self) -> &AppState<DieselCachedRepo> {
        self.state
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{MatrixLink, NewRequirementVersionLink, RequirementVersion};
    use crate::repository::LogRepository;
    use crate::repository::diesel_repo_mock::DieselRepoMock;
    use chrono::{NaiveDate, NaiveDateTime};
    use std::sync::{Arc, RwLock};

    fn timestamp() -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2024, 1, 1)
            .unwrap()
            .and_hms_opt(0, 0, 0)
            .unwrap()
    }

    fn state_with_repo(repo: DieselRepoMock) -> AppState<DieselCachedRepo> {
        AppState {
            repo: Arc::new(RwLock::new(DieselCachedRepo::new(repo, 0))),
        }
    }

    fn actor() -> User {
        let mut actor = DieselRepoMock::make_user(1, "actor", "");
        actor.is_admin = true;
        actor
    }

    #[test]
    fn delete_rejects_actor_without_project_access() {
        let mut repo = DieselRepoMock::default();
        repo.requirements.insert(1, requirement(1, 10, "REQ-1"));
        let state = state_with_repo(repo);
        let service = RequirementService::new(&state);
        let unauthorized = DieselRepoMock::make_user(9, "outsider", "");

        assert!(matches!(
            service.delete(&unauthorized, 1),
            Err(RepoError::Unauthorized)
        ));
        assert!(service.get_by_id(1).is_ok());
    }

    #[test]
    fn create_rejects_actor_without_project_access() {
        let repo = DieselRepoMock::default();
        let state = state_with_repo(repo);
        let service = RequirementService::new(&state);
        let unauthorized = DieselRepoMock::make_user(9, "outsider", "");

        assert!(matches!(
            service.create(&unauthorized, new_payload(), &[1], None, None),
            Err(RepoError::Unauthorized)
        ));
    }

    #[test]
    fn update_rejects_actor_without_project_access() {
        let mut repo = DieselRepoMock::default();
        repo.requirements.insert(1, requirement(1, 10, "REQ-1"));
        let state = state_with_repo(repo);
        let service = RequirementService::new(&state);
        let unauthorized = DieselRepoMock::make_user(9, "outsider", "");
        let mut payload = new_payload();
        payload.project_id = 10;

        assert!(matches!(
            service.update(&unauthorized, 1, payload, &[1], None, None),
            Err(RepoError::Unauthorized)
        ));
    }

    #[test]
    fn mutations_allow_project_member_with_edit_permission() {
        use crate::models::ProjectMember;
        use crate::permissions::ROLE_AUTHOR;

        let mut repo = DieselRepoMock::default();
        repo.project_members.push(ProjectMember {
            project_id: 10,
            user_id: 5,
            role: ROLE_AUTHOR,
            created_at: timestamp(),
            updated_at: timestamp(),
        });
        repo.requirements.insert(1, requirement(1, 10, "REQ-1"));
        let state = state_with_repo(repo);
        let service = RequirementService::new(&state);
        let member = DieselRepoMock::make_user(5, "author", "");

        let mut create_payload = new_payload();
        create_payload.project_id = 10;
        create_payload.author_id = member.id;
        create_payload.reviewer_id = member.id;
        create_payload.reference_code = "REQ-NEW".into();
        let id = service
            .create(&member, create_payload, &[1], None, None)
            .expect("author may create");

        let mut update_payload = new_payload();
        update_payload.project_id = 10;
        update_payload.title = "Updated".into();
        update_payload.reference_code = "REQ-1".into();
        let updated = service
            .update(&member, 1, update_payload, &[1], None, None)
            .expect("author may update");
        assert_eq!(updated.title, "Updated");

        service.delete(&member, id).expect("author may delete");
    }

    #[test]
    fn update_rejects_project_reassignment() {
        let mut repo = DieselRepoMock::default();
        repo.requirements.insert(1, requirement(1, 10, "REQ-1"));
        let state = state_with_repo(repo);
        let service = RequirementService::new(&state);
        let mut payload = new_payload();
        payload.project_id = 99;

        assert!(matches!(
            service.update(&actor(), 1, payload, &[1], None, None),
            Err(RepoError::CrossProjectViolation(_))
        ));
    }

    fn requirement(id: i32, project_id: i32, reference: &str) -> Requirement {
        Requirement {
            id,
            current_version_id: None,
            same_as_current: None,
            title: format!("Requirement {id}"),
            description: "Existing description".into(),
            status_id: 1,
            author_id: 1,
            reviewer_id: 1,
            reference_code: reference.into(),
            category_id: 1,
            parent_id: None,
            creation_date: timestamp(),
            update_date: timestamp(),
            deadline_date: Some(timestamp()),
            applicability_id: 1,
            justification: Some("because".into()),
            project_id,
            approval_state: "draft".to_string(),
            approved_by: None,
            approved_at: None,
            custom_fields: None,
        }
    }

    fn version(id: i32, requirement_id: i32, title: &str) -> RequirementVersion {
        RequirementVersion {
            id,
            requirement_id,
            title: title.into(),
            description: "Version description".into(),
            status_id: 1,
            author_id: 1,
            reviewer_id: 1,
            category_id: 1,
            applicability_id: 1,
            justification: None,
            deadline_date: Some(timestamp()),
            created_at: timestamp(),
            approval_state: "draft".into(),
            approved_by: None,
            approved_at: None,
            reviewed_by: None,
            reviewed_at: None,
        }
    }

    fn new_payload() -> NewRequirement {
        NewRequirement {
            id: None,
            title: "  Title  ".into(),
            description: "  Description  ".into(),
            author_id: 1,
            category_id: 1,
            status_id: 1,
            reference_code: "  REQ-123  ".into(),
            reviewer_id: 1,
            applicability_id: 1,
            justification: Some("   ".into()),
            project_id: 7,
        }
    }

    #[test]
    fn create_sanitizes_payload() {
        let repo = DieselRepoMock::default();
        let state = state_with_repo(repo);
        let service = RequirementService::new(&state);

        let payload = new_payload();
        let id = service.create(&actor(), payload, &[1], None, None).unwrap();

        let stored = service.get_by_id(id).unwrap();
        assert_eq!(stored.title, "Title");
        assert_eq!(stored.description, "Description");
        assert_eq!(stored.reference_code, "REQ-123");
        assert!(stored.justification.is_none());
    }

    #[test]
    fn create_rejects_invalid_reference() {
        let repo = DieselRepoMock::default();
        let state = state_with_repo(repo);
        let service = RequirementService::new(&state);

        let mut payload = new_payload();
        payload.reference_code = "invalid".into();

        let err = service
            .create(&actor(), payload, &[1], None, None)
            .unwrap_err();
        assert!(matches!(err, RepoError::BadInput(_)));
    }

    #[test]
    fn create_with_invalid_parent_link_rolls_back_requirement() {
        let mut repo = DieselRepoMock::default();
        let mut parent = requirement(10, 7, "REQ-PARENT");
        parent.current_version_id = Some(100);
        repo.requirements.insert(10, parent);
        repo.requirement_versions
            .insert(100, version(100, 10, "Parent"));
        let state = state_with_repo(repo);
        let service = RequirementService::new(&state);

        let result = service.create(
            &actor(),
            new_payload(),
            &[1],
            None,
            Some(vec![(999, "REFINES".into(), Some("bad target".into()))]),
        );

        assert!(result.is_err());
        assert!(service.get_by_id(11).is_err());
        assert!(
            service
                .get_parent_links_for_version(100)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn repository_atomic_create_rolls_back_when_parent_insert_fails() {
        let mut repo = DieselRepoMock::default();
        let result = repo.create_requirement_atomic(
            &new_payload(),
            &[1],
            None,
            &[NewRequirementVersionLink {
                source_version_id: 0,
                target_version_id: 999,
                link_type: "REFINES".into(),
                rationale: None,
                project_id: 7,
                metadata: None,
            }],
            1,
            None,
        );

        assert!(result.is_err());
        assert!(repo.requirements.is_empty());
        assert!(repo.requirement_versions.is_empty());
        assert!(repo.requirement_version_links.is_empty());
    }

    #[test]
    fn update_modifies_existing_requirement() {
        let mut repo = DieselRepoMock::default();
        repo.requirements.insert(1, requirement(1, 7, "REQ-001"));
        let state = state_with_repo(repo);
        let service = RequirementService::new(&state);

        let mut payload = new_payload();
        payload.title = "  Updated  ".into();
        payload.description = "  New Description  ".into();
        payload.reference_code = "  REQ-999  ".into();

        let updated = service
            .update(&actor(), 1, payload, &[1], None, None)
            .unwrap();
        assert_eq!(updated.title, "Updated");
        assert_eq!(updated.description, "New Description");
        assert_eq!(updated.reference_code, "REQ-999");
    }

    #[test]
    fn update_with_invalid_parent_replacement_preserves_previous_state() {
        let mut repo = DieselRepoMock::default();
        let mut child = requirement(1, 7, "REQ-CHILD");
        child.current_version_id = Some(10);
        let mut parent = requirement(2, 7, "REQ-PARENT");
        parent.current_version_id = Some(20);
        repo.requirements.insert(1, child);
        repo.requirements.insert(2, parent);
        repo.requirement_versions
            .insert(10, version(10, 1, "Child"));
        repo.requirement_versions
            .insert(20, version(20, 2, "Parent"));
        repo.requirement_version_links.push(RequirementVersionLink {
            id: 1,
            source_version_id: 10,
            target_version_id: 20,
            link_type: "REFINES".into(),
            rationale: Some("existing".into()),
            project_id: 7,
            created_at: timestamp(),
            metadata: None,
        });
        let state = state_with_repo(repo);
        let service = RequirementService::new(&state);

        let mut payload = new_payload();
        payload.title = "Changed".into();
        payload.reference_code = "REQ-CHANGED".into();
        let result = service.update(
            &actor(),
            1,
            payload,
            &[1],
            None,
            Some(vec![(999, "REFINES".into(), None)]),
        );

        assert!(result.is_err());
        let stored = service.get_by_id(1).unwrap();
        assert_eq!(stored.title, "Requirement 1");
        assert_eq!(stored.current_version_id, Some(10));
        let links = service.get_parent_links_for_version(10).unwrap();
        assert_eq!(links.len(), 1);
        assert_eq!(links[0].target_version_id, 20);
    }

    #[test]
    fn repository_atomic_update_rolls_back_when_parent_insert_fails() {
        let mut repo = DieselRepoMock::default();
        let mut child = requirement(1, 7, "REQ-CHILD");
        child.current_version_id = Some(10);
        let mut parent = requirement(2, 7, "REQ-PARENT");
        parent.current_version_id = Some(20);
        repo.requirements.insert(1, child);
        repo.requirements.insert(2, parent);
        repo.requirement_versions
            .insert(10, version(10, 1, "Child"));
        repo.requirement_versions
            .insert(20, version(20, 2, "Parent"));
        repo.requirement_version_links.push(RequirementVersionLink {
            id: 1,
            source_version_id: 10,
            target_version_id: 20,
            link_type: "REFINES".into(),
            rationale: Some("existing".into()),
            project_id: 7,
            created_at: timestamp(),
            metadata: None,
        });

        let mut payload = new_payload();
        payload.id = Some(1);
        payload.title = "Changed".into();
        payload.reference_code = "REQ-CHANGED".into();
        let result = repo.update_requirement_atomic(
            1,
            &payload,
            &[1],
            None,
            Some(&[NewRequirementVersionLink {
                source_version_id: 0,
                target_version_id: 999,
                link_type: "REFINES".into(),
                rationale: None,
                project_id: 7,
                metadata: None,
            }]),
            "Requirement updated",
            1,
            None,
        );

        assert!(matches!(result, Err(RepoError::NotFound)));
        let stored = repo.get_requirement_by_id(1).unwrap();
        assert_eq!(stored.title, "Requirement 1");
        assert_eq!(stored.current_version_id, Some(10));
        assert_eq!(repo.requirement_versions.len(), 2);
        assert_eq!(repo.requirement_version_links.len(), 1);
        assert_eq!(repo.requirement_version_links[0].source_version_id, 10);
        assert_eq!(repo.requirement_version_links[0].target_version_id, 20);
    }

    #[test]
    fn update_marks_traceability_links_suspect() {
        use crate::repository::MatrixRepository;

        let mut repo = DieselRepoMock::default();
        repo.requirements.insert(1, requirement(1, 7, "REQ-001"));
        repo.matrices.push(crate::models::MatrixLink {
            req_id: 1,
            verification_id: 10,
            creation_date: timestamp(),
            project_id: 7,
            suspect: false,
            suspect_at: None,
            suspect_reason: None,
            cleared_by: None,
            cleared_at: None,
            triggering_version_id: None,
            triggering_user_id: None,
        });
        let state = state_with_repo(repo);
        let service = RequirementService::new(&state);

        let mut payload = new_payload();
        payload.id = Some(1);
        payload.title = "Updated".into();
        payload.description = "New".into();
        payload.reference_code = "REQ-001".into();

        let _ = service
            .update(&actor(), 1, payload, &[1], None, None)
            .unwrap();

        let links = state.repo_read().get_matrix_by_project(7).unwrap();
        assert_eq!(links.len(), 1);
        assert!(
            links[0].suspect,
            "traceability link should be marked suspect after requirement update"
        );
        assert_eq!(
            links[0].suspect_reason.as_deref(),
            Some("Requirement updated")
        );
    }

    #[test]
    fn update_reparents_version_links_to_new_current_version() {
        use crate::models::RequirementVersionLink;

        let mut repo = DieselRepoMock::default();
        let v_parent = 100_i32;
        let v_child = 200_i32;
        let ts = timestamp();

        repo.requirement_versions.insert(
            v_parent,
            RequirementVersion {
                id: v_parent,
                requirement_id: 2,
                title: "Parent".into(),
                description: "".into(),
                status_id: 1,
                author_id: 1,
                reviewer_id: 1,
                category_id: 1,
                applicability_id: 1,
                justification: None,
                deadline_date: None,
                created_at: ts,
                approval_state: "draft".into(),
                approved_by: None,
                approved_at: None,
                reviewed_by: None,
                reviewed_at: None,
            },
        );
        repo.requirement_versions.insert(
            v_child,
            RequirementVersion {
                id: v_child,
                requirement_id: 1,
                title: "Child".into(),
                description: "".into(),
                status_id: 1,
                author_id: 1,
                reviewer_id: 1,
                category_id: 1,
                applicability_id: 1,
                justification: None,
                deadline_date: None,
                created_at: ts,
                approval_state: "draft".into(),
                approved_by: None,
                approved_at: None,
                reviewed_by: None,
                reviewed_at: None,
            },
        );

        let mut parent_req = requirement(2, 7, "REQ-P");
        parent_req.current_version_id = Some(v_parent);
        let mut child_req = requirement(1, 7, "REQ-C");
        child_req.current_version_id = Some(v_child);
        repo.requirements.insert(2, parent_req);
        repo.requirements.insert(1, child_req);

        repo.requirement_version_links.push(RequirementVersionLink {
            id: 1,
            source_version_id: v_child,
            target_version_id: v_parent,
            link_type: "DERIVES_FROM".into(),
            rationale: None,
            project_id: 7,
            created_at: ts,
            metadata: None,
        });
        repo.next_link_id = 2;
        repo.next_version_id = 1000;

        let state = state_with_repo(repo);
        let service = RequirementService::new(&state);

        assert_eq!(
            service.get_parent_requirement_ids_for_version(v_child),
            vec![2]
        );

        let mut payload = new_payload();
        payload.id = Some(1);
        payload.title = "Updated child".into();
        payload.description = "x".into();
        payload.reference_code = "REQ-C".into();
        payload.project_id = 7;

        let _ = service
            .update(&actor(), 1, payload, &[1], None, None)
            .unwrap();

        let updated = service.get_by_id(1).unwrap();
        let new_vid = updated.current_version_id.expect("new version");

        assert_eq!(
            service.get_parent_requirement_ids_for_version(new_vid),
            vec![2]
        );
        assert!(
            service
                .get_parent_links_for_version(v_child)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn delete_removes_requirement() {
        let mut repo = DieselRepoMock::default();
        repo.requirements.insert(2, requirement(2, 7, "REQ-002"));
        let state = state_with_repo(repo);
        let service = RequirementService::new(&state);

        let removed = service.delete(&actor(), 2).unwrap();
        assert_eq!(removed.id, 2);
        assert!(matches!(service.get_by_id(2), Err(RepoError::NotFound)));
    }

    #[test]
    fn list_by_project_filters_requirements() {
        let mut repo = DieselRepoMock::default();
        repo.requirements.insert(1, requirement(1, 7, "REQ-001"));
        repo.requirements.insert(2, requirement(2, 99, "REQ-002"));
        let state = state_with_repo(repo);
        let service = RequirementService::new(&state);

        let items = service.list_by_project(7).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].project_id, 7);
    }

    #[test]
    fn list_by_project_filtered_with_status_filter() {
        let mut repo = DieselRepoMock::default();
        let mut req1 = requirement(1, 7, "REQ-001");
        req1.status_id = 1;
        let mut req2 = requirement(2, 7, "REQ-002");
        req2.status_id = 2;
        repo.requirements.insert(1, req1);
        repo.requirements.insert(2, req2);
        let state = state_with_repo(repo);
        let service = RequirementService::new(&state);

        let items = service
            .list_by_project_filtered(7, Some(1), None, None, None)
            .unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].status_id, 1);
    }

    #[test]
    fn list_by_project_filtered_with_verification_filter() {
        let mut repo = DieselRepoMock::default();
        repo.requirements.insert(1, requirement(1, 7, "REQ-001"));
        repo.requirements.insert(2, requirement(2, 7, "REQ-002"));
        repo.requirement_verification_methods.push((1, 10));
        repo.requirement_verification_methods.push((2, 20));
        let state = state_with_repo(repo);
        let service = RequirementService::new(&state);

        let items = service
            .list_by_project_filtered(7, None, Some(10), None, None)
            .unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].id, 1);
    }

    #[test]
    fn list_by_project_filtered_with_category_filter() {
        let mut repo = DieselRepoMock::default();
        let mut req1 = requirement(1, 7, "REQ-001");
        req1.category_id = 100;
        let mut req2 = requirement(2, 7, "REQ-002");
        req2.category_id = 200;
        repo.requirements.insert(1, req1);
        repo.requirements.insert(2, req2);
        let state = state_with_repo(repo);
        let service = RequirementService::new(&state);

        let items = service
            .list_by_project_filtered(7, None, None, Some(100), None)
            .unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].category_id, 100);
    }

    #[test]
    fn list_by_project_filtered_with_applicability_filter() {
        let mut repo = DieselRepoMock::default();
        let mut req1 = requirement(1, 7, "REQ-001");
        req1.applicability_id = 5;
        let mut req2 = requirement(2, 7, "REQ-002");
        req2.applicability_id = 6;
        repo.requirements.insert(1, req1);
        repo.requirements.insert(2, req2);
        let state = state_with_repo(repo);
        let service = RequirementService::new(&state);

        let items = service
            .list_by_project_filtered(7, None, None, None, Some(5))
            .unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].applicability_id, 5);
    }

    #[test]
    fn list_by_project_filtered_with_multiple_filters() {
        let mut repo = DieselRepoMock::default();
        let mut req1 = requirement(1, 7, "REQ-001");
        req1.status_id = 1;
        req1.category_id = 100;
        let mut req2 = requirement(2, 7, "REQ-002");
        req2.status_id = 1;
        req2.category_id = 100;
        let mut req3 = requirement(3, 7, "REQ-003");
        req3.status_id = 2; // Different status
        req3.category_id = 100;
        repo.requirements.insert(1, req1);
        repo.requirements.insert(2, req2);
        repo.requirements.insert(3, req3);
        repo.requirement_verification_methods.push((1, 10));
        repo.requirement_verification_methods.push((2, 20));
        repo.requirement_verification_methods.push((3, 10));
        let state = state_with_repo(repo);
        let service = RequirementService::new(&state);

        let items = service
            .list_by_project_filtered(7, Some(1), Some(10), Some(100), None)
            .unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].id, 1);
    }

    #[test]
    fn list_by_project_filtered_returns_empty_when_no_matches() {
        let mut repo = DieselRepoMock::default();
        let mut req1 = requirement(1, 7, "REQ-001");
        req1.status_id = 1;
        repo.requirements.insert(1, req1);
        let state = state_with_repo(repo);
        let service = RequirementService::new(&state);

        let items = service
            .list_by_project_filtered(7, Some(999), None, None, None)
            .unwrap();
        assert_eq!(items.len(), 0);
    }

    #[test]
    fn list_by_project_filtered_sorts_by_reference_code() {
        let mut repo = DieselRepoMock::default();
        repo.requirements.insert(1, requirement(1, 7, "REQ-003"));
        repo.requirements.insert(2, requirement(2, 7, "REQ-001"));
        repo.requirements.insert(3, requirement(3, 7, "REQ-002"));
        let state = state_with_repo(repo);
        let service = RequirementService::new(&state);

        let items = service
            .list_by_project_filtered(7, None, None, None, None)
            .unwrap();
        assert_eq!(items.len(), 3);
        assert_eq!(items[0].reference_code, "REQ-001");
        assert_eq!(items[1].reference_code, "REQ-002");
        assert_eq!(items[2].reference_code, "REQ-003");
    }

    #[test]
    fn list_by_project_filtered_sorts_empty_reference_codes_last() {
        let mut repo = DieselRepoMock::default();
        let req1 = requirement(1, 7, "");
        let req2 = requirement(2, 7, "REQ-001");
        let req3 = requirement(3, 7, "");
        repo.requirements.insert(1, req1);
        repo.requirements.insert(2, req2);
        repo.requirements.insert(3, req3);
        let state = state_with_repo(repo);
        let service = RequirementService::new(&state);

        let items = service
            .list_by_project_filtered(7, None, None, None, None)
            .unwrap();
        assert_eq!(items.len(), 3);
        assert_eq!(items[0].reference_code, "REQ-001");
        // Empty reference codes should come after, sorted by ID
        assert!(items[1].reference_code.is_empty() || items[2].reference_code.is_empty());
    }

    #[test]
    fn create_requirement_version_link_rejects_invalid_link_type() {
        let mut repo = DieselRepoMock::default();
        let mut r1 = requirement(1, 7, "REQ-001");
        r1.current_version_id = Some(10);
        let mut r2 = requirement(2, 7, "REQ-002");
        r2.current_version_id = Some(20);
        repo.requirements.insert(1, r1);
        repo.requirements.insert(2, r2);
        repo.requirement_versions.insert(
            10,
            RequirementVersion {
                id: 10,
                requirement_id: 1,
                title: "R1".into(),
                description: "".into(),
                status_id: 1,
                author_id: 1,
                reviewer_id: 1,
                category_id: 1,
                applicability_id: 1,
                justification: None,
                deadline_date: None,
                created_at: timestamp(),
                approval_state: "draft".into(),
                approved_by: None,
                approved_at: None,
                reviewed_by: None,
                reviewed_at: None,
            },
        );
        repo.requirement_versions.insert(
            20,
            RequirementVersion {
                id: 20,
                requirement_id: 2,
                title: "R2".into(),
                description: "".into(),
                status_id: 1,
                author_id: 1,
                reviewer_id: 1,
                category_id: 1,
                applicability_id: 1,
                justification: None,
                deadline_date: None,
                created_at: timestamp(),
                approval_state: "draft".into(),
                approved_by: None,
                approved_at: None,
                reviewed_by: None,
                reviewed_at: None,
            },
        );
        let state = state_with_repo(repo);
        let service = RequirementService::new(&state);

        let err = service
            .create_requirement_version_link(&actor(), 20, 10, "INVALID_TYPE", 7, None, None)
            .unwrap_err();
        assert!(matches!(err, RepoError::BadInput(_)));
    }

    /// Link source version comes from project 7, target from project 99 → must be rejected.
    #[test]
    fn create_requirement_version_link_rejects_cross_project_versions() {
        let mut repo = DieselRepoMock::default();
        // Source: version 10 → requirement 1 in project 7
        let mut r1 = requirement(1, 7, "REQ-001");
        r1.current_version_id = Some(10);
        // Target: version 20 → requirement 2 in project 99
        let mut r2 = requirement(2, 99, "REQ-002");
        r2.current_version_id = Some(20);
        repo.requirements.insert(1, r1);
        repo.requirements.insert(2, r2);
        repo.requirement_versions.insert(
            10,
            RequirementVersion {
                id: 10,
                requirement_id: 1,
                title: "R1".into(),
                description: "".into(),
                status_id: 1,
                author_id: 1,
                reviewer_id: 1,
                category_id: 1,
                applicability_id: 1,
                justification: None,
                deadline_date: None,
                created_at: timestamp(),
                approval_state: "draft".into(),
                approved_by: None,
                approved_at: None,
                reviewed_by: None,
                reviewed_at: None,
            },
        );
        repo.requirement_versions.insert(
            20,
            RequirementVersion {
                id: 20,
                requirement_id: 2,
                title: "R2".into(),
                description: "".into(),
                status_id: 1,
                author_id: 1,
                reviewer_id: 1,
                category_id: 1,
                applicability_id: 1,
                justification: None,
                deadline_date: None,
                created_at: timestamp(),
                approval_state: "draft".into(),
                approved_by: None,
                approved_at: None,
                reviewed_by: None,
                reviewed_at: None,
            },
        );
        let state = state_with_repo(repo);
        let service = RequirementService::new(&state);

        let err = service
            .create_requirement_version_link(&actor(), 10, 20, "DERIVES_FROM", 7, None, None)
            .unwrap_err();
        assert!(
            matches!(err, RepoError::CrossProjectViolation(_)),
            "expected CrossProjectViolation, got {:?}",
            err
        );
    }

    /// Mock repo with requirements 1..=n in project 7, requirement `i` at current version `i * 10`.
    fn repo_with_linkable_requirements(n: i32) -> DieselRepoMock {
        let mut repo = DieselRepoMock::default();
        for i in 1..=n {
            let mut r = requirement(i, 7, &format!("REQ-{i:03}"));
            r.current_version_id = Some(i * 10);
            repo.requirements.insert(i, r);
            repo.requirement_versions.insert(
                i * 10,
                RequirementVersion {
                    id: i * 10,
                    requirement_id: i,
                    title: format!("R{i}"),
                    description: "".into(),
                    status_id: 1,
                    author_id: 1,
                    reviewer_id: 1,
                    category_id: 1,
                    applicability_id: 1,
                    justification: None,
                    deadline_date: None,
                    created_at: timestamp(),
                    approval_state: "draft".into(),
                    approved_by: None,
                    approved_at: None,
                    reviewed_by: None,
                    reviewed_at: None,
                },
            );
        }
        repo
    }

    fn is_cycle_error(err: &RepoError) -> bool {
        matches!(err, RepoError::BadInput(msg) if msg.contains("cycle"))
    }

    /// Issue #330: a second link type between the same pair is not a cycle.
    #[test]
    fn create_requirement_version_link_allows_another_type_on_same_pair() {
        let state = state_with_repo(repo_with_linkable_requirements(2));
        let service = RequirementService::new(&state);
        service
            .create_requirement_version_link(&actor(), 10, 20, "REFINES", 7, None, None)
            .expect("first link");
        service
            .create_requirement_version_link(&actor(), 10, 20, "DEPENDS_ON", 7, None, None)
            .expect("parallel link of another type must be allowed");
    }

    /// Issue #330: A -> C is a shortcut, not a cycle, when A -> B -> C already exists.
    #[test]
    fn create_requirement_version_link_allows_transitive_shortcut() {
        let state = state_with_repo(repo_with_linkable_requirements(3));
        let service = RequirementService::new(&state);
        service
            .create_requirement_version_link(&actor(), 10, 20, "DERIVES_FROM", 7, None, None)
            .expect("A -> B");
        service
            .create_requirement_version_link(&actor(), 20, 30, "DERIVES_FROM", 7, None, None)
            .expect("B -> C");
        service
            .create_requirement_version_link(&actor(), 10, 30, "DEPENDS_ON", 7, None, None)
            .expect("A -> C shortcut must be allowed");
    }

    /// Issue #330: closing A -> B -> C -> A is rejected by the application check.
    #[test]
    fn create_requirement_version_link_rejects_real_cycle() {
        let state = state_with_repo(repo_with_linkable_requirements(3));
        let service = RequirementService::new(&state);
        service
            .create_requirement_version_link(&actor(), 10, 20, "DERIVES_FROM", 7, None, None)
            .expect("A -> B");
        service
            .create_requirement_version_link(&actor(), 20, 30, "DERIVES_FROM", 7, None, None)
            .expect("B -> C");
        let err = service
            .create_requirement_version_link(&actor(), 30, 10, "DEPENDS_ON", 7, None, None)
            .unwrap_err();
        assert!(is_cycle_error(&err), "expected cycle error, got {err:?}");
    }

    #[test]
    fn create_requirement_version_link_rejects_self_link() {
        let state = state_with_repo(repo_with_linkable_requirements(1));
        let service = RequirementService::new(&state);
        let err = service
            .create_requirement_version_link(&actor(), 10, 10, "DEPENDS_ON", 7, None, None)
            .unwrap_err();
        // Rejected before the cycle check, with its own message.
        assert!(matches!(err, RepoError::BadInput(_)), "got {err:?}");
    }

    #[test]
    fn get_by_parent_id_returns_children() {
        use crate::models::entities::RequirementVersionLink;
        let mut repo = DieselRepoMock::default();
        // Parent requirement (id=1) with current_version_id=10
        let mut req1 = requirement(1, 7, "REQ-001");
        req1.current_version_id = Some(10);
        // Child requirements (id=2 with version 20, id=3 with version 30)
        let mut req2 = requirement(2, 7, "REQ-002");
        req2.current_version_id = Some(20);
        let mut req3 = requirement(3, 7, "REQ-003");
        req3.current_version_id = Some(30);
        let mut req4 = requirement(4, 7, "REQ-004");
        req4.current_version_id = Some(40);
        repo.requirements.insert(1, req1);
        repo.requirements.insert(2, req2);
        repo.requirements.insert(3, req3);
        repo.requirements.insert(4, req4);
        // Insert RequirementVersions
        repo.requirement_versions.insert(
            10,
            RequirementVersion {
                id: 10,
                requirement_id: 1,
                title: "R1".into(),
                description: "".into(),
                status_id: 1,
                author_id: 1,
                reviewer_id: 1,
                category_id: 1,
                applicability_id: 1,
                justification: None,
                deadline_date: None,
                created_at: timestamp(),
                approval_state: "draft".into(),
                approved_by: None,
                approved_at: None,
                reviewed_by: None,
                reviewed_at: None,
            },
        );
        repo.requirement_versions.insert(
            20,
            RequirementVersion {
                id: 20,
                requirement_id: 2,
                title: "R2".into(),
                description: "".into(),
                status_id: 1,
                author_id: 1,
                reviewer_id: 1,
                category_id: 1,
                applicability_id: 1,
                justification: None,
                deadline_date: None,
                created_at: timestamp(),
                approval_state: "draft".into(),
                approved_by: None,
                approved_at: None,
                reviewed_by: None,
                reviewed_at: None,
            },
        );
        repo.requirement_versions.insert(
            30,
            RequirementVersion {
                id: 30,
                requirement_id: 3,
                title: "R3".into(),
                description: "".into(),
                status_id: 1,
                author_id: 1,
                reviewer_id: 1,
                category_id: 1,
                applicability_id: 1,
                justification: None,
                deadline_date: None,
                created_at: timestamp(),
                approval_state: "draft".into(),
                approved_by: None,
                approved_at: None,
                reviewed_by: None,
                reviewed_at: None,
            },
        );
        // Links: req2 -> req1, req3 -> req1 (source=child version, target=parent version)
        repo.requirement_version_links.push(RequirementVersionLink {
            id: 1,
            source_version_id: 20,
            target_version_id: 10,
            link_type: "DERIVES_FROM".into(),
            rationale: None,
            project_id: 7,
            created_at: timestamp(),
            metadata: None,
        });
        repo.requirement_version_links.push(RequirementVersionLink {
            id: 2,
            source_version_id: 30,
            target_version_id: 10,
            link_type: "DERIVES_FROM".into(),
            rationale: None,
            project_id: 7,
            created_at: timestamp(),
            metadata: None,
        });
        // req4 -> req2 (not a child of req1)
        repo.requirement_version_links.push(RequirementVersionLink {
            id: 3,
            source_version_id: 40,
            target_version_id: 20,
            link_type: "DERIVES_FROM".into(),
            rationale: None,
            project_id: 7,
            created_at: timestamp(),
            metadata: None,
        });
        let state = state_with_repo(repo);
        let service = RequirementService::new(&state);

        let children = service.get_by_parent_id(1).unwrap();
        assert_eq!(children.len(), 2);
        assert!(children.iter().any(|r| r.id == 2));
        assert!(children.iter().any(|r| r.id == 3));
    }

    #[test]
    fn get_by_parent_id_returns_empty_when_no_children() {
        let mut repo = DieselRepoMock::default();
        repo.requirements.insert(1, requirement(1, 7, "REQ-001"));
        let state = state_with_repo(repo);
        let service = RequirementService::new(&state);

        let children = service.get_by_parent_id(999).unwrap();
        assert_eq!(children.len(), 0);
    }

    #[test]
    fn get_linked_verifications_returns_verifications_for_requirement() {
        let mut repo = DieselRepoMock::default();
        repo.requirements.insert(1, requirement(1, 7, "REQ-001"));
        let verification1 = Verification {
            id: 10,
            name: "Verification 1".into(),
            description: "Desc".into(),
            source: "manual".into(),
            status_id: 1,
            reference_code: "VER-1".into(),
            parent_id: None,
            project_id: 7,
            verification_method_id: None,
            author_id: 1,
            reviewer_id: 1,
            status_set_by: None,
            status_set_at: None,
        };
        repo.verifications.insert(10, verification1);
        repo.matrices.push(MatrixLink {
            req_id: 1,
            verification_id: 10,
            creation_date: timestamp(),
            project_id: 7,
            suspect: false,
            suspect_at: None,
            suspect_reason: None,
            cleared_by: None,
            cleared_at: None,
            triggering_version_id: None,
            triggering_user_id: None,
        });
        let state = state_with_repo(repo);
        let service = RequirementService::new(&state);

        let verifications = service.get_linked_verifications(1).unwrap();
        assert_eq!(verifications.len(), 1);
        assert_eq!(verifications[0].id, 10);
    }

    #[test]
    fn create_propagates_validation_errors() {
        let repo = DieselRepoMock::default();
        let state = state_with_repo(repo);
        let service = RequirementService::new(&state);

        // Create payload with invalid data that will fail validation
        let mut payload = new_payload();
        payload.title = "".to_string(); // Empty title should fail validation

        let result = service.create(&actor(), payload, &[1], None, None);
        assert!(result.is_err());
        assert!(matches!(result.unwrap_err(), RepoError::BadInput(_)));
    }

    #[test]
    fn update_returns_not_found_when_requirement_does_not_exist() {
        let repo = DieselRepoMock::default();
        let state = state_with_repo(repo);
        let service = RequirementService::new(&state);

        let payload = new_payload();
        let result = service.update(&actor(), 999, payload, &[1], None, None);
        assert!(matches!(result, Err(RepoError::NotFound)));
    }

    #[test]
    fn delete_returns_not_found_when_requirement_does_not_exist() {
        let repo = DieselRepoMock::default();
        let state = state_with_repo(repo);
        let service = RequirementService::new(&state);

        let result = service.delete(&actor(), 999);
        assert!(matches!(result, Err(RepoError::NotFound)));
    }

    #[test]
    fn list_by_project_returns_empty_for_nonexistent_project() {
        let repo = DieselRepoMock::default();
        let state = state_with_repo(repo);
        let service = RequirementService::new(&state);

        let items = service.list_by_project(999).unwrap();
        assert_eq!(items.len(), 0);
    }

    #[test]
    fn get_by_id_returns_not_found_for_nonexistent_id() {
        let repo = DieselRepoMock::default();
        let state = state_with_repo(repo);
        let service = RequirementService::new(&state);

        let result = service.get_by_id(999);
        assert!(matches!(result, Err(RepoError::NotFound)));
    }

    // ── cross-project verification methods ───────────────────────────────────

    /// Assigning a verification method that belongs to a different project must
    /// be rejected with `CrossProjectViolation`.
    #[test]
    fn create_rejects_verification_method_from_different_project() {
        use crate::models::entities::VerificationMethod;

        let mut repo = DieselRepoMock::default();
        // Verification method belongs to project 99, but the requirement will be
        // created in project 7 (via new_payload()).
        repo.verification_methods.insert(
            5,
            VerificationMethod {
                id: 5,
                title: "Foreign VM".into(),
                description: "".into(),
                tag: "VM-005".into(),
                project_id: 99,
            },
        );
        let state = state_with_repo(repo);
        let service = RequirementService::new(&state);

        let err = service
            .create(&actor(), new_payload(), &[5], None, None)
            .unwrap_err();
        assert!(
            matches!(err, RepoError::CrossProjectViolation(_)),
            "expected CrossProjectViolation, got {:?}",
            err
        );
    }

    // ── cross-project custom field values ────────────────────────────────────

    /// Supplying a custom field definition that belongs to a different project
    /// must be rejected with `CrossProjectViolation`.
    #[test]
    fn create_rejects_custom_field_from_different_project() {
        use crate::models::entities::CustomFieldDefinition;
        use crate::models::forms::CustomFieldValueInput;

        let mut repo = DieselRepoMock::default();
        // Custom field definition belongs to project 99, requirement goes into project 7.
        repo.custom_field_definitions.insert(
            10,
            CustomFieldDefinition {
                id: 10,
                project_id: 99,
                label: "Foreign Field".into(),
                field_type: "text".into(),
                enum_values: None,
                sort_order: 0,
                created_at: timestamp(),
            },
        );
        let state = state_with_repo(repo);
        let service = RequirementService::new(&state);

        let custom_fields = vec![CustomFieldValueInput {
            field_id: 10,
            value: Some("bad".into()),
        }];
        let err = service
            .create(&actor(), new_payload(), &[], Some(&custom_fields), None)
            .unwrap_err();
        assert!(
            matches!(err, RepoError::CrossProjectViolation(_)),
            "expected CrossProjectViolation, got {:?}",
            err
        );
    }

    /// Project 7 owns category, status and applicability 1; project 8 owns 2.
    fn two_catalogs() -> DieselRepoMock {
        use crate::models::{Applicability, Category, RequirementStatus};
        let mut repo = DieselRepoMock::default();
        for (id, project_id) in [(1, 7), (2, 8)] {
            let (title, tag) = (format!("Entry {id}"), format!("E{id}"));
            repo.categories.insert(
                id,
                Category {
                    id,
                    title: title.clone(),
                    description: String::new(),
                    tag: tag.clone(),
                    project_id,
                },
            );
            repo.requirement_statuses.insert(
                id,
                RequirementStatus {
                    id,
                    title: title.clone(),
                    description: String::new(),
                    tag: tag.clone(),
                    project_id,
                    is_system: false,
                    tag_color: None,
                },
            );
            repo.applicability.insert(
                id,
                Applicability {
                    id,
                    title,
                    description: String::new(),
                    tag,
                    project_id,
                },
            );
        }
        repo
    }

    #[test]
    fn create_and_update_reject_catalog_entries_of_another_project() {
        let changes: [fn(&mut NewRequirement); 3] = [
            |p| p.category_id = 2,
            |p| p.status_id = 2,
            |p| p.applicability_id = 2,
        ];
        for change in changes {
            let mut repo = two_catalogs();
            repo.requirements.insert(1, requirement(1, 7, "REQ-1"));
            let state = state_with_repo(repo);
            let service = RequirementService::new(&state);
            let mut payload = new_payload();
            change(&mut payload);
            assert!(matches!(
                service.create(&actor(), payload.clone(), &[], None, None),
                Err(RepoError::CrossProjectViolation(_))
            ));
            assert!(matches!(
                service.update(&actor(), 1, payload, &[], None, None),
                Err(RepoError::CrossProjectViolation(_))
            ));
        }
    }

    #[test]
    fn update_keeps_an_older_foreign_reference_editable() {
        let mut repo = two_catalogs();
        let mut old = requirement(1, 7, "REQ-1");
        old.applicability_id = 2;
        repo.requirements.insert(1, old);
        let state = state_with_repo(repo);
        let service = RequirementService::new(&state);
        let mut payload = new_payload();
        payload.applicability_id = 2;
        assert!(
            service
                .update(&actor(), 1, payload.clone(), &[], None, None)
                .is_ok()
        );
        payload.applicability_id = 1;
        assert!(
            service
                .update(&actor(), 1, payload, &[], None, None)
                .is_ok()
        );
    }

    fn membership(project_id: i32, user_id: i32) -> crate::models::ProjectMember {
        crate::models::ProjectMember {
            project_id,
            user_id,
            role: crate::permissions::ROLE_AUTHOR,
            created_at: timestamp(),
            updated_at: timestamp(),
        }
    }

    #[test]
    fn author_and_reviewer_must_be_members_or_the_actor() {
        let mut repo = two_catalogs();
        repo.project_members.push(membership(7, 5));
        let state = state_with_repo(repo);
        let service = RequirementService::new(&state);
        let create = |author_id, reviewer_id| {
            let mut payload = new_payload();
            payload.author_id = author_id;
            payload.reviewer_id = reviewer_id;
            service.create(&actor(), payload, &[], None, None)
        };
        for (author_id, reviewer_id, field) in [(9, 1, "author_id"), (1, 9, "reviewer_id")] {
            assert!(matches!(
                create(author_id, reviewer_id),
                Err(RepoError::BadInput(message)) if message.contains(field)
            ));
        }
        create(5, 5).expect("members");
        create(1, 5).expect("the actor need not be a member");
    }

    #[test]
    fn update_keeps_the_author_who_left_but_takes_no_other_outsider() {
        let mut repo = two_catalogs();
        let mut old = requirement(1, 7, "REQ-1");
        old.author_id = 9;
        old.reviewer_id = 9;
        repo.requirements.insert(1, old);
        let state = state_with_repo(repo);
        let service = RequirementService::new(&state);
        let mut payload = new_payload();
        payload.author_id = 9;
        payload.reviewer_id = 9;
        service
            .update(&actor(), 1, payload.clone(), &[], None, None)
            .expect("unchanged people");
        payload.reviewer_id = 8;
        assert!(matches!(
            service.update(&actor(), 1, payload, &[], None, None),
            Err(RepoError::BadInput(_))
        ));
    }

    #[test]
    fn version_links_are_recorded_in_the_audit_log() {
        let state = state_with_repo(repo_with_linkable_requirements(2));
        let service = RequirementService::new(&state);
        let link = service
            .create_requirement_version_link(&actor(), 10, 20, "DERIVES_FROM", 7, None, None)
            .unwrap();
        service
            .delete_requirement_version_link(&actor(), 7, link.id)
            .unwrap();

        let logs = state
            .repo_read()
            .get_logs_by_entity("REQUIREMENT", 1)
            .unwrap();
        assert_eq!(logs.len(), 2);
        for log in &logs {
            assert_eq!((log.user_id, log.project_id), (actor().id, Some(7)));
        }
        let texts: Vec<_> = logs
            .iter()
            .filter_map(|l| l.description.as_deref())
            .collect();
        assert!(texts.contains(&"Link DERIVES_FROM from REQ-001 to REQ-002 added"));
        assert!(texts.contains(&"Link DERIVES_FROM from REQ-001 to REQ-002 removed"));
    }
}
