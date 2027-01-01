// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Marreq

//! Service handling project level operations.

use crate::app::{AppState, DieselCachedRepo};
use crate::helper_functions::generate_unique_project_slug;
use crate::models::NewVerificationMethod;
use crate::models::{ActionType, EntityType, NewLog};
use crate::models::{
    NewApplicability, NewCategory, NewProject, NewProjectMember, NewProjectRow, Project,
    UpdateProject, User,
};
use crate::namespaces::{NamespaceEntity, resolve_project_namespace_entity};
use crate::repository::errors::RepoError;
use crate::repository::{
    AttachmentsRepository, LogRepository, ProjectMembersRepository, ProjectPurge,
    ProjectsRepository,
};
use crate::services::AuditLog;
use crate::services::status_service::StatusService;
use crate::services::{ApplicabilityService, CategoryService, VerificationMethodService};
use crate::validation::{sanitize_optional_string, sanitize_string, validate_project};

/// High level project operations backed by the shared [`AppState`].
/// Proof that a project was just created by [`ProjectService::create`].
///
/// Only this module can build one, so the `*_bootstrap` methods of the
/// configuration services (which seed defaults without a permission check)
/// cannot be reached from any other path (issue #288).
pub struct ProjectBootstrap {
    project_id: i32,
}

impl ProjectBootstrap {
    pub fn project_id(&self) -> i32 {
        self.project_id
    }

    /// Fail unless `project_id` is the project this bootstrap is for.
    pub(crate) fn check(&self, project_id: i32) -> Result<(), RepoError> {
        if project_id == self.project_id {
            Ok(())
        } else {
            Err(RepoError::CrossProjectViolation(
                "bootstrap payload targets another project".into(),
            ))
        }
    }

    #[cfg(test)]
    pub(crate) fn for_tests(project_id: i32) -> Self {
        Self { project_id }
    }
}

pub struct ProjectService<'a> {
    state: &'a AppState<DieselCachedRepo>,
}

impl<'a> ProjectService<'a> {
    /// Create a new service instance bound to the provided application state.
    pub fn new(state: &'a AppState<DieselCachedRepo>) -> Self {
        Self { state }
    }

    /// Retrieve all projects.
    pub fn list_all(&self) -> Result<Vec<Project>, RepoError> {
        self.state.repo_read().get_projects_all()
    }

    /// Retrieve a project by identifier.
    pub fn get_by_id(&self, id: i32) -> Result<Project, RepoError> {
        self.state.repo_read().get_project_by_id(id)
    }

    /// Retrieve a project by slug.
    pub fn get_by_slug(&self, slug: &str) -> Result<Project, RepoError> {
        self.state.repo_read().get_project_by_slug(slug)
    }

    pub fn get_by_user_namespace_and_slug(
        &self,
        username: &str,
        slug: &str,
    ) -> Result<Project, RepoError> {
        self.state
            .repo_read()
            .get_project_by_user_namespace_and_slug(username, slug)
    }

    pub fn get_by_group_namespace_and_slug(
        &self,
        group_slug: &str,
        slug: &str,
    ) -> Result<Project, RepoError> {
        self.state
            .repo_read()
            .get_project_by_group_namespace_and_slug(group_slug, slug)
    }

    pub fn get_by_namespace_and_slug(
        &self,
        namespace: &str,
        slug: &str,
    ) -> Result<Project, RepoError> {
        let repo = self.state.repo_read();
        match resolve_project_namespace_entity(&*repo, namespace)? {
            NamespaceEntity::User(user) => {
                repo.get_project_by_user_namespace_and_slug(&user.username, slug)
            }
            NamespaceEntity::Group(group) => {
                repo.get_project_by_group_namespace_and_slug(&group.slug, slug)
            }
        }
    }

    /// Retrieve all projects that the specified user is a member of.
    pub fn get_by_user_id(&self, id: i32) -> Result<Vec<Project>, RepoError> {
        let repo = self.state.repo_read();
        let memberships = repo.get_projects_for_user(id)?;

        let mut projects = Vec::with_capacity(memberships.len());

        for membership in memberships {
            match repo.get_project_by_id(membership.project_id) {
                Ok(project) => projects.push(project),
                Err(RepoError::NotFound) => continue,
                Err(err) => return Err(err),
            }
        }

        projects.sort_by_key(|a| a.name.to_lowercase());

        Ok(projects)
    }

    /// Create a new project entry and log the action.
    ///
    /// This method creates the project and automatically initializes default
    /// requirement and test statuses based on the hardcoded enums.
    pub fn create(&self, actor: &User, mut payload: NewProject) -> Result<i32, RepoError> {
        // If no owner provided, assign the actor as owner
        if payload.owner_id.is_none() {
            payload.owner_id = Some(actor.id);
        }

        self.prepare_new_payload(&mut payload)?;
        let slug = self.generate_slug(&payload.name, None)?;

        let owner_id = payload.owner_id.unwrap_or(actor.id);
        let id = {
            let mut repo = self.state.repo_write();
            let id = repo.insert_new_project(&NewProjectRow {
                name: payload.name.clone(),
                slug,
                description: payload.description.clone(),
                owner_id: payload.owner_id,
                status: payload.status,
                group_id: payload.group_id,
            })?;
            if let Err(err) = repo.add_project_member(&NewProjectMember {
                project_id: id,
                user_id: owner_id,
                role: 1, // Owner
            }) {
                drop(repo);
                self.discard(actor, id);
                return Err(err);
            }
            id
        };
        if let Err(err) = self.seed_defaults(actor, id) {
            self.discard(actor, id);
            return Err(err);
        }

        if let Ok(project) = self.get_by_id(id) {
            self.audit_created(actor, id, &project);
        }
        Ok(id)
    }

    /// Give a new project its default statuses, workflow and catalog.
    fn seed_defaults(&self, actor: &User, id: i32) -> Result<(), RepoError> {
        // Seed the project defaults through the explicit trusted path: the
        // actor need not be a member (e.g. `owner_id` names someone else).
        let bootstrap = ProjectBootstrap { project_id: id };
        StatusService::new(self.state).initialize_default_statuses(&bootstrap)?;
        super::requirement_workflow_service::RequirementWorkflowService::new(self.state)
            .initialize_default_workflow(&bootstrap)?;

        let default_methods = [
            (
                "Inspection",
                "Nondestructive examination of a system or component",
                "INSP",
            ),
            ("Test", "Execution-based verification", "TEST"),
            ("Analysis", "Analysis-based verification", "ANALYSIS"),
            ("Review", "Review-based verification", "REVIEW"),
        ];
        let method_service = VerificationMethodService::new(self.state);
        for (title, description, tag) in default_methods {
            method_service.create_bootstrap(
                &bootstrap,
                NewVerificationMethod {
                    id: None,
                    title: title.to_string(),
                    description: description.to_string(),
                    tag: tag.to_string(),
                    project_id: id,
                },
            )?;
        }

        // One default category and applicability so the new-requirement form can be submitted
        CategoryService::new(self.state).create_bootstrap(
            &bootstrap,
            actor,
            NewCategory {
                id: None,
                title: "Default".into(),
                description: "Default category".into(),
                tag: "DEF".into(),
                project_id: id,
            },
        )?;
        ApplicabilityService::new(self.state).create_bootstrap(
            &bootstrap,
            actor,
            NewApplicability {
                id: None,
                title: "Default".into(),
                description: "Default applicability".into(),
                tag: "DEF".into(),
                project_id: id,
            },
        )?;
        Ok(())
    }

    /// Update an existing project entry and log the change.
    pub fn update(
        &self,
        actor: &User,
        id: i32,
        mut payload: UpdateProject,
    ) -> Result<Project, RepoError> {
        let before = self.get_by_id(id)?;

        // Handle owner_id logic before validation
        if payload.owner_id.is_none() {
            // Without an owner in the payload the project keeps the one it has.
            payload.owner_id = before.owner_id;
        }
        if payload.owner_id != before.owner_id && !Self::can_transfer(actor, &before) {
            return Err(RepoError::Unauthorized);
        }

        self.prepare_update_payload(&mut payload)?;
        payload.slug = None;

        {
            let mut repo = self.state.repo_write();
            let updated = repo.edit_project(id, &payload)?;
            if !updated {
                return Err(RepoError::NotFound);
            }
        }

        let after = self.get_by_id(id)?;
        self.audit_updated(actor, &before, &after);
        Ok(after)
    }

    /// Whether `actor` may delete the project: its owner or an instance
    /// administrator (issue #349). Other project Admins may not.
    pub fn can_delete(actor: &User, project: &Project) -> bool {
        actor.is_admin || project.owner_id == Some(actor.id)
    }

    /// Whether `actor` may give the project another owner. Same rule as deletion:
    /// otherwise any project Admin could take the project over and delete it.
    pub fn can_transfer(actor: &User, project: &Project) -> bool {
        Self::can_delete(actor, project)
    }

    /// Archive the project (issue #381): it becomes read-only for everyone and
    /// leaves the everyday project lists until unarchived. Same rule as
    /// deletion: the owner or an instance administrator.
    pub fn archive(&self, actor: &User, id: i32) -> Result<Project, RepoError> {
        self.set_archived(actor, id, true)
    }

    /// Unarchive the project: it is editable and listed again, unchanged.
    pub fn unarchive(&self, actor: &User, id: i32) -> Result<Project, RepoError> {
        self.set_archived(actor, id, false)
    }

    fn set_archived(&self, actor: &User, id: i32, archive: bool) -> Result<Project, RepoError> {
        let project = self.get_by_id(id)?;
        if !Self::can_delete(actor, &project) {
            return Err(RepoError::Unauthorized);
        }
        if project.is_archived() == archive {
            return Err(RepoError::Duplicate(if archive {
                "the project is already archived".into()
            } else {
                "the project is not archived".into()
            }));
        }
        let (at, by) = if archive {
            (Some(chrono::Utc::now().naive_utc()), Some(actor.id))
        } else {
            (None, None)
        };
        self.state.repo_write().set_project_archived(id, at, by)?;
        let after = self.get_by_id(id)?;

        let (action, verb) = if archive {
            (ActionType::Archive, "Archived")
        } else {
            (ActionType::Unarchive, "Unarchived")
        };
        let log = NewLog {
            user_id: actor.id,
            action_type: action.to_string(),
            entity_type: EntityType::Project.to_string(),
            entity_id: Some(id),
            project_id: Some(id),
            old_values: serde_json::to_string(&project).ok(),
            new_values: serde_json::to_string(&after).ok(),
            description: Some(format!("{verb} project {} ({})", after.name, after.slug)),
            ip_address: None,
            user_agent: None,
        };
        if let Err(_e) = self.state.repo_write().insert_log(&log) {
            #[cfg(debug_assertions)]
            eprintln!("audit: failed to log archiving of project {id}: {_e}");
        }
        Ok(after)
    }

    /// Delete a project and everything in it (issue #349), then remove the
    /// attachment files no other project uses and record the deletion in the
    /// audit log. The log entry has no `project_id`, so it outlives the project.
    pub fn delete(&self, actor: &User, id: i32) -> Result<ProjectPurge, RepoError> {
        let project = self.get_by_id(id)?;
        if !Self::can_delete(actor, &project) {
            return Err(RepoError::Unauthorized);
        }
        self.purge(actor, id)
    }

    /// Remove a project that could not be created completely.
    pub(crate) fn discard(&self, actor: &User, id: i32) {
        if let Err(err) = self.purge(actor, id) {
            eprintln!("[marreq] could not remove the incomplete project {id}: {err}");
        }
    }

    /// Delete the project and its unused files, and log it. Does not panic on a
    /// poisoned lock: it also runs while a failed import unwinds.
    fn purge(&self, actor: &User, id: i32) -> Result<ProjectPurge, RepoError> {
        let purge = self.state.try_repo_write()?.delete_project(id)?;

        if let Some(storage) = crate::storage::installed() {
            for sha in &purge.attachment_blobs {
                let state = self.state;
                let _ = storage.delete_if_unused(sha, || {
                    state
                        .try_repo_read()
                        .and_then(|repo| repo.attachment_blob_in_use(sha))
                        .unwrap_or(true)
                });
            }
        }

        let p = &purge.project;
        let log = NewLog {
            user_id: actor.id,
            action_type: ActionType::Delete.to_string(),
            entity_type: EntityType::Project.to_string(),
            entity_id: Some(p.id),
            project_id: None,
            old_values: serde_json::to_string(p).ok(),
            new_values: None,
            description: Some(format!(
                "Deleted project {} ({}): {} requirements, {} verifications, {} baselines, {} attachments",
                p.name,
                p.slug,
                purge.requirements,
                purge.verifications,
                purge.baselines,
                purge.attachments
            )),
            ip_address: None,
            user_agent: None,
        };
        let logged = self
            .state
            .try_repo_write()
            .and_then(|mut repo| repo.insert_log(&log));
        if let Err(_e) = logged {
            #[cfg(debug_assertions)]
            eprintln!("audit: failed to log deletion of project {}: {_e}", p.id);
        }
        Ok(purge)
    }

    fn prepare_new_payload(&self, payload: &mut NewProject) -> Result<(), RepoError> {
        if matches!(payload.group_id, Some(group_id) if group_id <= 0) {
            payload.group_id = None;
        }

        sanitize_string(&mut payload.name);
        sanitize_optional_string(&mut payload.description);

        validate_project(payload).map_err(|err| RepoError::BadInput(err.to_string()))
    }

    fn prepare_update_payload(&self, payload: &mut UpdateProject) -> Result<(), RepoError> {
        if matches!(payload.group_id, Some(group_id) if group_id <= 0) {
            payload.group_id = None;
        }

        sanitize_string(&mut payload.name);
        sanitize_optional_string(&mut payload.description);

        let mut clone = NewProject {
            name: payload.name.clone(),
            description: payload.description.clone(),
            status: payload.status.unwrap_or_default(),
            // The owner is required only on creation: a project whose owner's account
            // was removed can still be edited.
            owner_id: payload.owner_id.or(Some(0)),
            group_id: payload.group_id,
        };
        self.prepare_new_payload(&mut clone)
    }

    fn generate_slug(
        &self,
        name_or_slug_seed: &str,
        exclude_project_id: Option<i32>,
    ) -> Result<String, RepoError> {
        let existing = self.existing_slugs(exclude_project_id)?;
        Ok(generate_unique_project_slug(name_or_slug_seed, existing))
    }

    fn existing_slugs(&self, exclude_project_id: Option<i32>) -> Result<Vec<String>, RepoError> {
        let projects = self.state.repo_read().get_projects_all()?;
        let mut slugs: Vec<String> = projects
            .into_iter()
            .filter(|project| exclude_project_id != Some(project.id))
            .map(|project| project.slug)
            .collect();
        slugs.extend(
            crate::namespaces::RESERVED_NAMESPACE_SEGMENTS
                .iter()
                .map(|segment| (*segment).to_string()),
        );
        Ok(slugs)
    }
}

impl AuditLog for ProjectService<'_> {
    fn app_state(&self) -> &AppState<DieselCachedRepo> {
        self.state
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::ProjectMember;
    use crate::repository::diesel_repo_mock::DieselRepoMock;
    use crate::services::StatusService;
    use crate::status_enums::ProjectStatus;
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
        DieselRepoMock::make_user(7, "actor", "")
    }

    fn project(id: i32, name: &str) -> Project {
        Project {
            id,
            name: name.into(),
            description: Some("Existing description".into()),
            creation_date: Some(timestamp()),
            update_date: Some(timestamp()),
            status: ProjectStatus::Active,
            owner_id: Some(1),
            slug: name.to_lowercase().replace(' ', "-"),
            group_id: None,
            archived_at: None,
            archived_by: None,
        }
    }

    #[test]
    fn create_trims_input_and_drops_blank_description() {
        let repo = DieselRepoMock::default();
        let state = state_with_repo(repo);
        let service = ProjectService::new(&state);

        let payload = NewProject {
            name: "  Project Phoenix  ".into(),
            description: Some("   ".into()),
            status: ProjectStatus::Active,
            owner_id: Some(1),
            group_id: None,
        };

        let id = service.create(&actor(), payload).unwrap();
        let stored = service.get_by_id(id).unwrap();

        assert_eq!(stored.name, "Project Phoenix");
        assert_eq!(stored.description, None);
        assert_eq!(stored.status, ProjectStatus::Active);
    }

    #[test]
    fn create_rejects_invalid_name() {
        let repo = DieselRepoMock::default();
        let state = state_with_repo(repo);
        let service = ProjectService::new(&state);

        let payload = NewProject {
            name: " ".into(),
            description: None,
            status: ProjectStatus::Completed,
            owner_id: None,
            group_id: None,
        };

        let err = service.create(&actor(), payload).unwrap_err();
        assert!(matches!(err, RepoError::BadInput(_)));
    }

    #[test]
    fn create_treats_non_positive_group_id_as_none() {
        let repo = DieselRepoMock::default();
        let state = state_with_repo(repo);
        let service = ProjectService::new(&state);

        let payload = NewProject {
            name: "Grouped Project".into(),
            description: None,
            status: ProjectStatus::Active,
            owner_id: Some(1),
            group_id: Some(0),
        };

        let id = service.create(&actor(), payload).unwrap();
        let stored = service.get_by_id(id).unwrap();

        assert_eq!(stored.group_id, None);
    }

    #[test]
    fn create_initializes_default_statuses() {
        let repo = DieselRepoMock::default();
        let state = state_with_repo(repo);
        let service = ProjectService::new(&state);
        let status_service = StatusService::new(&state);

        let payload = NewProject {
            name: "Test Project".into(),
            description: None,
            status: ProjectStatus::Active,
            owner_id: Some(1),
            group_id: None,
        };

        let project_id = service.create(&actor(), payload).unwrap();

        // Verify requirement statuses were created
        let req_statuses = status_service.list_requirement_statuses().unwrap();
        let project_req_statuses: Vec<_> = req_statuses
            .iter()
            .filter(|s| s.project_id == project_id)
            .collect();
        assert_eq!(
            project_req_statuses.len(),
            6,
            "Should have 6 requirement statuses"
        );

        // Verify test statuses were created
        let test_statuses = status_service.list_verification_statuses().unwrap();
        let project_test_statuses: Vec<_> = test_statuses
            .iter()
            .filter(|s| s.project_id == project_id)
            .collect();
        assert_eq!(
            project_test_statuses.len(),
            4,
            "Should have 4 test statuses"
        );

        // Verify specific status titles exist
        let req_titles: Vec<_> = project_req_statuses
            .iter()
            .map(|s| s.title.as_str())
            .collect();
        // The default requirement workflow takes over the seeded statuses.
        for title in [
            "Draft",
            "In review",
            "Approved",
            "Verified",
            "Rejected",
            "Obsolete",
        ] {
            assert!(
                req_titles.contains(&title),
                "missing {title}: {req_titles:?}"
            );
        }
        let workflow =
            crate::services::requirement_workflow_service::RequirementWorkflowService::new(&state)
                .load(project_id)
                .unwrap();
        assert!(workflow.enabled);
        assert_eq!(workflow.initial_state().unwrap().title, "Draft");
        assert!(crate::requirement_workflow::validate(&workflow).is_empty());

        let test_titles: Vec<_> = project_test_statuses
            .iter()
            .map(|s| s.title.as_str())
            .collect();
        assert!(test_titles.contains(&"Passed"));
        assert!(test_titles.contains(&"Failed"));
        assert!(test_titles.contains(&"Pending"));
        assert!(test_titles.contains(&"In Progress"));
    }

    #[test]
    fn update_trims_and_persists_changes() {
        let mut repo = DieselRepoMock::default();
        repo.projects.insert(1, project(1, "Legacy"));
        let state = state_with_repo(repo);
        let service = ProjectService::new(&state);

        let mut owner = actor();
        owner.id = 1;
        let payload = UpdateProject {
            name: "  Modernized  ".into(),
            description: Some("  Updated description  ".into()),
            status: Some(ProjectStatus::OnHold),
            owner_id: Some(2),
            slug: None,
            group_id: None,
        };

        let updated = service.update(&owner, 1, payload).unwrap();
        assert_eq!(updated.name, "Modernized");
        assert_eq!(updated.description.as_deref(), Some("Updated description"));
        assert_eq!(updated.status, ProjectStatus::OnHold);
        assert_eq!(updated.owner_id, Some(2));
    }

    #[test]
    fn update_treats_non_positive_group_id_as_none() {
        let mut repo = DieselRepoMock::default();
        let mut existing = project(1, "Legacy");
        existing.group_id = Some(4);
        repo.projects.insert(1, existing);
        let state = state_with_repo(repo);
        let service = ProjectService::new(&state);

        let payload = UpdateProject {
            name: "Legacy".into(),
            description: Some("Still grouped".into()),
            status: Some(ProjectStatus::Active),
            owner_id: Some(1),
            slug: None,
            group_id: Some(0),
        };

        let updated = service.update(&actor(), 1, payload).unwrap();
        assert_eq!(updated.group_id, None);
    }

    #[test]
    fn update_returns_not_found_for_missing_project() {
        let repo = DieselRepoMock::default();
        let state = state_with_repo(repo);
        let service = ProjectService::new(&state);

        let payload = UpdateProject {
            name: "Valid".into(),
            description: Some("Desc".into()),
            status: Some(ProjectStatus::Active),
            owner_id: None,
            slug: None,
            group_id: None,
        };

        let err = service.update(&actor(), 99, payload).unwrap_err();
        assert!(matches!(err, RepoError::NotFound));
    }

    #[test]
    fn update_preserves_existing_owner_when_none_provided() {
        let mut repo = DieselRepoMock::default();
        repo.projects.insert(1, project(1, "Legacy"));
        let state = state_with_repo(repo);
        let service = ProjectService::new(&state);

        let payload = UpdateProject {
            name: "Legacy".into(),
            description: Some("Still around".into()),
            status: Some(ProjectStatus::Active),
            owner_id: None,
            slug: None,
            group_id: None,
        };

        let updated = service.update(&actor(), 1, payload).unwrap();
        assert_eq!(updated.owner_id, Some(1));
    }

    #[test]
    fn update_leaves_a_project_without_owner_unowned() {
        let mut repo = DieselRepoMock::default();
        let mut orphaned = project(2, "Orphaned");
        orphaned.owner_id = None;
        repo.projects.insert(2, orphaned);
        let state = state_with_repo(repo);
        let service = ProjectService::new(&state);

        let mut editor = actor();
        editor.id = 314;

        let payload = UpdateProject {
            name: "Orphaned".into(),
            description: Some("Needs owner".into()),
            status: Some(ProjectStatus::Active),
            owner_id: None,
            slug: None,
            group_id: None,
        };

        let updated = service.update(&editor, 2, payload).unwrap();
        assert_eq!(updated.owner_id, None);
    }

    #[test]
    fn get_by_user_id_returns_sorted_membership_projects() {
        let mut repo = DieselRepoMock::default();
        repo.projects.insert(1, project(1, "Beta Initiative"));
        repo.projects.insert(2, project(2, "Alpha Mission"));
        repo.projects.insert(3, project(3, "Gamma Plan"));

        let now = timestamp();
        repo.project_members.push(ProjectMember {
            project_id: 1,
            user_id: 42,
            role: 1,
            created_at: now,
            updated_at: now,
        });
        repo.project_members.push(ProjectMember {
            project_id: 2,
            user_id: 42,
            role: 2,
            created_at: now,
            updated_at: now,
        });
        repo.project_members.push(ProjectMember {
            project_id: 3,
            user_id: 7,
            role: 1,
            created_at: now,
            updated_at: now,
        });
        repo.project_members.push(ProjectMember {
            project_id: 99,
            user_id: 42,
            role: 1,
            created_at: now,
            updated_at: now,
        });

        let state = state_with_repo(repo);
        let service = ProjectService::new(&state);

        let projects = service.get_by_user_id(42).unwrap();

        assert_eq!(projects.len(), 2);
        assert_eq!(projects[0].name, "Alpha Mission");
        assert_eq!(projects[1].name, "Beta Initiative");
    }

    fn owned_by(id: i32, name: &str, owner: i32) -> Project {
        Project {
            owner_id: Some(owner),
            ..project(id, name)
        }
    }

    fn requirement_in(id: i32, project_id: i32) -> crate::models::Requirement {
        crate::models::Requirement {
            id,
            current_version_id: None,
            same_as_current: None,
            title: format!("R{id}"),
            description: String::new(),
            status_id: 1,
            author_id: 7,
            reviewer_id: 7,
            reference_code: format!("REQ-{id}"),
            category_id: 1,
            parent_id: None,
            creation_date: timestamp(),
            update_date: timestamp(),
            deadline_date: None,
            applicability_id: 1,
            justification: None,
            project_id,
            approval_state: "draft".into(),
            approved_by: None,
            approved_at: None,
            custom_fields: None,
        }
    }

    #[test]
    fn the_owner_deletes_the_project_and_its_data_only() {
        let mut repo = DieselRepoMock::default();
        repo.projects.insert(4, owned_by(4, "To remove", 7));
        repo.projects.insert(5, owned_by(5, "Keep", 7));
        repo.requirements.insert(40, requirement_in(40, 4));
        repo.requirements.insert(50, requirement_in(50, 5));
        let state = state_with_repo(repo);
        let service = ProjectService::new(&state);

        let purge = service.delete(&actor(), 4).unwrap();
        assert_eq!(purge.project.id, 4);
        assert_eq!(purge.requirements, 1);
        assert!(matches!(service.get_by_id(4), Err(RepoError::NotFound)));
        assert!(service.get_by_id(5).is_ok());

        let repo = state.repo_read();
        let inner = repo.inner_repo();
        assert!(!inner.requirements.contains_key(&40));
        assert!(inner.requirements.contains_key(&50));
        let log = inner.logs.last().expect("audit entry");
        assert_eq!(log.action_type, "DELETE");
        assert_eq!(log.entity_type, "PROJECT");
        assert_eq!(log.entity_id, Some(4));
        assert_eq!(log.project_id, None, "the entry must outlive the project");
        assert!(
            log.description
                .as_deref()
                .unwrap()
                .contains("1 requirements")
        );
    }

    #[test]
    fn an_instance_admin_may_delete_but_other_project_admins_may_not() {
        let mut repo = DieselRepoMock::default();
        repo.projects
            .insert(4, owned_by(4, "Owned by someone else", 99));
        let state = state_with_repo(repo);
        let service = ProjectService::new(&state);

        assert!(matches!(
            service.delete(&actor(), 4),
            Err(RepoError::Unauthorized)
        ));
        assert!(service.get_by_id(4).is_ok());

        let mut admin = actor();
        admin.is_admin = true;
        assert!(service.delete(&admin, 4).is_ok());
        assert!(matches!(
            service.delete(&admin, 4),
            Err(RepoError::NotFound)
        ));
    }

    #[test]
    fn list_all_reads_all_projects() {
        let mut repo = DieselRepoMock::default();
        repo.projects.insert(1, project(1, "A"));
        repo.projects.insert(2, project(2, "B"));
        let state = state_with_repo(repo);
        let service = ProjectService::new(&state);

        let mut projects = service.list_all().unwrap();
        projects.sort_by_key(|p| p.id);
        assert_eq!(projects.len(), 2);
        assert_eq!(projects[0].name, "A");
        assert_eq!(projects[1].name, "B");
    }

    #[test]
    fn get_by_user_id_returns_empty_for_user_without_projects() {
        let repo = DieselRepoMock::default();
        let state = state_with_repo(repo);
        let service = ProjectService::new(&state);

        let projects = service.get_by_user_id(42).unwrap();
        assert_eq!(projects.len(), 0);
    }

    #[test]
    fn get_by_user_id_returns_user_projects_sorted_by_name() {
        let mut repo = DieselRepoMock::default();
        repo.projects.insert(1, project(1, "Zebra Project"));
        repo.projects.insert(2, project(2, "Alpha Project"));
        repo.projects.insert(3, project(3, "Beta Project"));

        let now = timestamp();
        repo.project_members.push(ProjectMember {
            project_id: 1,
            user_id: 42,
            role: 1,
            created_at: now,
            updated_at: now,
        });
        repo.project_members.push(ProjectMember {
            project_id: 2,
            user_id: 42,
            role: 2,
            created_at: now,
            updated_at: now,
        });
        repo.project_members.push(ProjectMember {
            project_id: 3,
            user_id: 99,
            role: 1,
            created_at: now,
            updated_at: now,
        });

        let state = state_with_repo(repo);
        let service = ProjectService::new(&state);

        let projects = service.get_by_user_id(42).unwrap();
        assert_eq!(projects.len(), 2);
        assert_eq!(projects[0].name, "Alpha Project");
        assert_eq!(projects[1].name, "Zebra Project");
    }

    #[test]
    fn get_by_user_id_handles_case_insensitive_sorting() {
        let mut repo = DieselRepoMock::default();
        repo.projects.insert(1, project(1, "beta project"));
        repo.projects.insert(2, project(2, "Alpha Project"));
        repo.projects.insert(3, project(3, "CHARLIE PROJECT"));

        let now = timestamp();
        repo.project_members.push(ProjectMember {
            project_id: 1,
            user_id: 42,
            role: 1,
            created_at: now,
            updated_at: now,
        });
        repo.project_members.push(ProjectMember {
            project_id: 2,
            user_id: 42,
            role: 2,
            created_at: now,
            updated_at: now,
        });
        repo.project_members.push(ProjectMember {
            project_id: 3,
            user_id: 42,
            role: 3,
            created_at: now,
            updated_at: now,
        });

        let state = state_with_repo(repo);
        let service = ProjectService::new(&state);

        let projects = service.get_by_user_id(42).unwrap();
        assert_eq!(projects.len(), 3);
        assert_eq!(projects[0].name, "Alpha Project");
        assert_eq!(projects[1].name, "beta project");
        assert_eq!(projects[2].name, "CHARLIE PROJECT");
    }

    #[test]
    fn get_by_user_id_skips_deleted_projects() {
        let mut repo = DieselRepoMock::default();
        repo.projects.insert(1, project(1, "Existing Project"));

        let now = timestamp();
        repo.project_members.push(ProjectMember {
            project_id: 1,
            user_id: 42,
            role: 1,
            created_at: now,
            updated_at: now,
        });
        repo.project_members.push(ProjectMember {
            project_id: 99,
            user_id: 42,
            role: 2,
            created_at: now,
            updated_at: now,
        });

        let state = state_with_repo(repo);
        let service = ProjectService::new(&state);

        let projects = service.get_by_user_id(42).unwrap();
        assert_eq!(projects.len(), 1);
        assert_eq!(projects[0].name, "Existing Project");
    }

    #[test]
    fn get_by_user_id_handles_repo_error_gracefully() {
        let repo = DieselRepoMock::default();
        let state = state_with_repo(repo);
        let service = ProjectService::new(&state);

        // This should not panic and should return an error or empty result
        let result = service.get_by_user_id(42);
        assert!(result.is_ok());
        assert_eq!(result.unwrap().len(), 0);
    }

    #[test]
    fn get_by_user_id_returns_projects_in_consistent_order() {
        let mut repo = DieselRepoMock::default();
        repo.projects.insert(1, project(1, "Project B"));
        repo.projects.insert(2, project(2, "Project A"));
        repo.projects.insert(3, project(3, "Project C"));

        let now = timestamp();
        for project_id in [1, 2, 3] {
            repo.project_members.push(ProjectMember {
                project_id,
                user_id: 42,
                role: 1,
                created_at: now,
                updated_at: now,
            });
        }

        let state = state_with_repo(repo);
        let service = ProjectService::new(&state);

        // Call multiple times to ensure consistent ordering
        let projects1 = service.get_by_user_id(42).unwrap();
        let projects2 = service.get_by_user_id(42).unwrap();
        let projects3 = service.get_by_user_id(42).unwrap();

        assert_eq!(projects1.len(), 3);
        assert_eq!(projects2.len(), 3);
        assert_eq!(projects3.len(), 3);

        for i in 0..3 {
            assert_eq!(projects1[i].name, projects2[i].name);
            assert_eq!(projects2[i].name, projects3[i].name);
        }

        assert_eq!(projects1[0].name, "Project A");
        assert_eq!(projects1[1].name, "Project B");
        assert_eq!(projects1[2].name, "Project C");
    }
}
