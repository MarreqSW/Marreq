// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Marreq

//! Verification service for managing verification (test case) business logic.
//!
//! This service handles all verification-related operations including CRUD operations,
//! validation, caching, and audit logging.

use crate::app::{AppState, DieselCachedRepo};
use crate::models::{NewVerification, User, Verification};
use crate::permissions::{Permission, require_member_or_actor};
use crate::repository::LookupRepository;
use crate::repository::errors::RepoError;
use crate::repository::{RequirementsRepository, VerificationChange, VerificationsRepository};
use crate::services::AuditLog;
use crate::validation::require_same_project;

/// Service wrapper that provides verification operations backed by the shared AppState.
pub struct VerificationService<'a> {
    state: &'a AppState<DieselCachedRepo>,
}

impl<'a> VerificationService<'a> {
    /// Create a new service instance bound to the provided state.
    pub fn new(state: &'a AppState<DieselCachedRepo>) -> Self {
        Self { state }
    }

    fn require_write_access(&self, actor: &User, project_id: i32) -> Result<(), RepoError> {
        crate::authorization::require_project_permission_for_service(
            &*self.state.repo_read(),
            actor,
            project_id,
            Permission::EditRequirements,
        )
    }

    /// Retrieve all Verification entries.
    pub fn list_all(&self) -> Result<Vec<Verification>, RepoError> {
        self.state.repo_read().get_verifications_all()
    }

    /// Retrieve Verification entries scoped to a project.
    pub fn list_by_project(&self, project_id: i32) -> Result<Vec<Verification>, RepoError> {
        self.state
            .repo_read()
            .get_verifications_by_project(project_id)
    }

    /// Retrieve a single Verification by identifier.
    pub fn get_by_id(&self, id: i32) -> Result<Verification, RepoError> {
        self.state.repo_read().get_verification_by_id(id)
    }

    /// Return the title of a verification method by id, if it exists.
    pub fn get_verification_method_title(&self, id: i32) -> Option<String> {
        self.state
            .repo_read()
            .get_verification_method_by_id(id)
            .ok()
            .map(|m| m.title)
    }

    /// Reject methods that are missing or belong to another project's catalog.
    pub fn require_method_in_project(
        &self,
        method_id: i32,
        project_id: i32,
    ) -> Result<(), RepoError> {
        let method = match self
            .state
            .repo_read()
            .get_verification_method_by_id(method_id)
        {
            Ok(m) => m,
            Err(RepoError::NotFound) => {
                return Err(RepoError::BadInput(
                    "verification_method_id is not in this project catalog".into(),
                ));
            }
            Err(e) => return Err(e),
        };
        if method.project_id != project_id {
            return Err(RepoError::BadInput(
                "verification_method_id is not in this project catalog".into(),
            ));
        }
        Ok(())
    }

    /// Reject a status, parent or method of another project, and an author or
    /// reviewer who is not a member (nor the actor). On update only the
    /// values that change are checked, so older rows can still be edited. An
    /// unknown id is left to the database's foreign keys.
    fn require_references_in_project(
        &self,
        actor: &User,
        new: &NewVerification,
        before: Option<&Verification>,
    ) -> Result<(), RepoError> {
        let repo = self.state.repo_read();
        if before.is_none_or(|b| b.status_id != new.status_id) {
            let found = repo.get_verification_status_by_id(new.status_id);
            require_same_project(found.map(|s| s.project_id), new.project_id, "status_id")?;
        }
        if let Some(id) = new.parent_id
            && before.is_none_or(|b| b.parent_id != new.parent_id)
        {
            let found = repo.get_verification_by_id(id);
            require_same_project(found.map(|v| v.project_id), new.project_id, "parent_id")?;
        }
        if let Some(id) = new.verification_method_id
            && before.is_none_or(|b| b.verification_method_id != new.verification_method_id)
        {
            let found = repo.get_verification_method_by_id(id);
            require_same_project(
                found.map(|m| m.project_id),
                new.project_id,
                "verification_method_id",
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

    /// Get verifications by status.
    pub fn get_by_status(&self, status_id: i32) -> Result<Vec<Verification>, RepoError> {
        Ok(self
            .state
            .repo_read()
            .get_verifications_all()?
            .into_iter()
            .filter(|v| v.status_id == status_id)
            .collect())
    }

    /// Get verifications by parent (hierarchical structure).
    pub fn get_by_parent(&self, parent_id: i32) -> Result<Vec<Verification>, RepoError> {
        let parent = match self.state.repo_read().get_verification_by_id(parent_id) {
            Ok(p) => p,
            Err(RepoError::NotFound) => return Ok(Vec::new()),
            Err(e) => return Err(e),
        };
        Ok(self
            .state
            .repo_read()
            .get_verifications_by_project(parent.project_id)?
            .into_iter()
            .filter(|v| v.parent_id == Some(parent_id))
            .collect())
    }

    /// Create a new verification entry and log the action.
    pub fn create(&self, user: &User, new_verification: NewVerification) -> Result<i32, RepoError> {
        self.create_with_idempotency(user, new_verification, None)
    }

    pub fn create_with_idempotency(
        &self,
        user: &User,
        new_verification: NewVerification,
        mcp_idempotency_identity: Option<&str>,
    ) -> Result<i32, RepoError> {
        self.require_write_access(user, new_verification.project_id)?;
        self.require_references_in_project(user, &new_verification, None)?;
        let id = {
            let mut repo = self.state.repo_write();
            repo.insert_verification_idempotent(&new_verification, mcp_idempotency_identity)?
        };

        self.audit_created(user, id, &new_verification);
        Ok(id)
    }

    /// Update an existing verification entry and log the change.
    pub fn update(
        &self,
        user: &User,
        id: i32,
        updated_verification: NewVerification,
    ) -> Result<Verification, RepoError> {
        self.save(
            user,
            &VerificationChange {
                id,
                new: &updated_verification,
                requirement_ids: None,
                expected: None,
                expected_requirement_ids: None,
                actor_id: user.id,
            },
        )
    }

    /// Save a verification, and its requirement links if given, as a whole.
    pub fn save(
        &self,
        user: &User,
        change: &VerificationChange<'_>,
    ) -> Result<Verification, RepoError> {
        let id = change.id;
        let before = self.get_by_id(id)?;
        self.require_write_access(user, before.project_id)?;
        if change.new.project_id != before.project_id {
            return Err(RepoError::CrossProjectViolation(
                "verification project cannot be changed".into(),
            ));
        }

        self.require_references_in_project(user, change.new, Some(&before))?;
        for &requirement_id in change.requirement_ids.unwrap_or_default() {
            let found = self.state.repo_read().get_requirement_by_id(requirement_id);
            match found {
                Ok(requirement) if requirement.project_id == before.project_id => {}
                Ok(_) | Err(RepoError::NotFound) => {
                    return Err(RepoError::BadInput(format!(
                        "requirement {requirement_id} is not in this project"
                    )));
                }
                Err(error) => return Err(error),
            }
        }
        self.state.repo_write().save_verification(change)?;

        let after = self.get_by_id(id)?;
        self.audit_updated(user, &before, &after);
        Ok(after)
    }

    /// Delete a verification entry and log the removal.
    pub fn delete(&self, user: &User, id: i32) -> Result<Verification, RepoError> {
        let existing = self.get_by_id(id)?;
        self.require_write_access(user, existing.project_id)?;
        let deleted = {
            let mut repo = self.state.repo_write();
            repo.delete_verification(id)?
        };
        let _ = super::attachment_service::on_entity_deleted(
            self.state,
            deleted.project_id,
            super::attachment_service::AttachmentEntity::Verification,
            deleted.id,
        );

        self.audit_deleted(user, &deleted);
        Ok(deleted)
    }
}

impl AuditLog for VerificationService<'_> {
    fn app_state(&self) -> &AppState<DieselCachedRepo> {
        self.state
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::VerificationMethod;
    use crate::repository::diesel_repo_mock::DieselRepoMock;
    use std::sync::{Arc, RwLock};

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
        repo.verifications.insert(1, verification(1, 10, "VER-1"));
        let state = state_with_repo(repo);
        let service = VerificationService::new(&state);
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
        let service = VerificationService::new(&state);
        let unauthorized = DieselRepoMock::make_user(9, "outsider", "");

        assert!(matches!(
            service.create(&unauthorized, new_payload(10)),
            Err(RepoError::Unauthorized)
        ));
    }

    #[test]
    fn update_rejects_actor_without_project_access() {
        let mut repo = DieselRepoMock::default();
        repo.verifications.insert(1, verification(1, 10, "VER-1"));
        let state = state_with_repo(repo);
        let service = VerificationService::new(&state);
        let unauthorized = DieselRepoMock::make_user(9, "outsider", "");

        assert!(matches!(
            service.update(&unauthorized, 1, new_payload(10)),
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
            created_at: chrono::NaiveDate::from_ymd_opt(2024, 1, 1)
                .unwrap()
                .and_hms_opt(0, 0, 0)
                .unwrap(),
            updated_at: chrono::NaiveDate::from_ymd_opt(2024, 1, 1)
                .unwrap()
                .and_hms_opt(0, 0, 0)
                .unwrap(),
        });
        repo.verifications.insert(1, verification(1, 10, "VER-1"));
        let state = state_with_repo(repo);
        let service = VerificationService::new(&state);
        let member = DieselRepoMock::make_user(5, "author", "");

        let mut created = new_payload(10);
        created.author_id = member.id;
        created.reviewer_id = member.id;
        let id = service.create(&member, created).expect("author may create");

        let mut payload = new_payload(10);
        payload.name = "Updated".into();
        let updated = service
            .update(&member, 1, payload)
            .expect("author may update");
        assert_eq!(updated.name, "Updated");

        service.delete(&member, id).expect("author may delete");
    }

    #[test]
    fn update_rejects_project_reassignment() {
        let mut repo = DieselRepoMock::default();
        repo.verifications.insert(1, verification(1, 10, "VER-1"));
        let state = state_with_repo(repo);
        let service = VerificationService::new(&state);

        assert!(matches!(
            service.update(&actor(), 1, new_payload(99)),
            Err(RepoError::CrossProjectViolation(_))
        ));
    }

    fn verification(id: i32, project_id: i32, reference: &str) -> Verification {
        Verification {
            id,
            name: format!("Verification {id}"),
            description: "desc".into(),
            source: "manual".into(),
            status_id: 1,
            reference_code: reference.into(),
            parent_id: Some(1),
            project_id,
            verification_method_id: None,
            author_id: 1,
            reviewer_id: 1,
            status_set_by: None,
            status_set_at: None,
        }
    }

    fn new_payload(project_id: i32) -> NewVerification {
        NewVerification {
            id: None,
            reference_code: "VER-1".into(),
            name: "Case".into(),
            description: "Description".into(),
            source: "manual".into(),
            status_id: 1,
            parent_id: Some(1),
            project_id,
            verification_method_id: None,
            author_id: 1,
            reviewer_id: 1,
        }
    }

    #[test]
    fn create_inserts_verification_entry() {
        let repo = DieselRepoMock::default();
        let state = state_with_repo(repo);
        let service = VerificationService::new(&state);

        let payload = new_payload(3);
        let id = service.create(&actor(), payload).unwrap();

        let stored = service.get_by_id(id).unwrap();
        assert_eq!(stored.name, "Case");
        assert_eq!(stored.project_id, 3);
    }

    #[test]
    fn update_modifies_existing_verification() {
        let mut repo = DieselRepoMock::default();
        repo.verifications.insert(1, verification(1, 3, "VER-1"));
        let state = state_with_repo(repo);
        let service = VerificationService::new(&state);

        let mut payload = new_payload(3);
        payload.name = "Updated".into();
        payload.description = "New".into();

        let updated = service.update(&actor(), 1, payload).unwrap();
        assert_eq!(updated.name, "Updated");
        assert_eq!(updated.description, "New");
        assert_eq!(updated.project_id, 3);
    }

    #[test]
    fn delete_removes_verification() {
        let mut repo = DieselRepoMock::default();
        repo.verifications.insert(2, verification(2, 4, "VER-2"));
        let state = state_with_repo(repo);
        let service = VerificationService::new(&state);

        let removed = service.delete(&actor(), 2).unwrap();
        assert_eq!(removed.id, 2);
        assert!(matches!(service.get_by_id(2), Err(RepoError::NotFound)));
    }

    #[test]
    fn list_by_project_filters_verifications() {
        let mut repo = DieselRepoMock::default();
        repo.verifications.insert(1, verification(1, 8, "VER-1"));
        repo.verifications.insert(2, verification(2, 9, "VER-2"));
        let state = state_with_repo(repo);
        let service = VerificationService::new(&state);

        let items = service.list_by_project(8).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].reference_code, "VER-1");
    }

    #[test]
    fn require_method_in_project_accepts_catalog_method() {
        let mut repo = DieselRepoMock::default();
        repo.verification_methods.insert(
            10,
            VerificationMethod {
                id: 10,
                title: "Test".into(),
                description: String::new(),
                tag: "T".into(),
                project_id: 8,
            },
        );
        let state = state_with_repo(repo);
        let service = VerificationService::new(&state);
        assert!(service.require_method_in_project(10, 8).is_ok());
    }

    #[test]
    fn require_method_in_project_rejects_foreign_and_missing() {
        let mut repo = DieselRepoMock::default();
        repo.verification_methods.insert(
            10,
            VerificationMethod {
                id: 10,
                title: "Test".into(),
                description: String::new(),
                tag: "T".into(),
                project_id: 8,
            },
        );
        let state = state_with_repo(repo);
        let service = VerificationService::new(&state);
        assert!(matches!(
            service.require_method_in_project(10, 1),
            Err(RepoError::BadInput(_))
        ));
        assert!(matches!(
            service.require_method_in_project(99, 8),
            Err(RepoError::BadInput(_))
        ));
    }

    #[test]
    fn create_handles_missing_required_fields() {
        let repo = DieselRepoMock::default();
        let state = state_with_repo(repo);
        let service = VerificationService::new(&state);

        let mut payload = new_payload(1);
        payload.name = "".to_string();

        let result = service.create(&actor(), payload);
        assert!(result.is_ok());
    }

    #[test]
    fn update_returns_not_found_when_verification_does_not_exist() {
        let repo = DieselRepoMock::default();
        let state = state_with_repo(repo);
        let service = VerificationService::new(&state);

        let payload = new_payload(1);
        let result = service.update(&actor(), 999, payload);
        assert!(matches!(result, Err(RepoError::NotFound)));
    }

    #[test]
    fn update_handles_missing_verification() {
        let repo = DieselRepoMock::default();
        let state = state_with_repo(repo);
        let service = VerificationService::new(&state);

        let payload = new_payload(1);
        let result = service.update(&actor(), 999, payload);
        assert!(matches!(result, Err(RepoError::NotFound)));
    }

    #[test]
    fn delete_returns_not_found_when_verification_does_not_exist() {
        let repo = DieselRepoMock::default();
        let state = state_with_repo(repo);
        let service = VerificationService::new(&state);

        let result = service.delete(&actor(), 999);
        assert!(matches!(result, Err(RepoError::NotFound)));
    }

    #[test]
    fn list_by_project_returns_empty_for_nonexistent_project() {
        let repo = DieselRepoMock::default();
        let state = state_with_repo(repo);
        let service = VerificationService::new(&state);

        let items = service.list_by_project(999).unwrap();
        assert_eq!(items.len(), 0);
    }

    #[test]
    fn get_by_id_returns_not_found_for_nonexistent_id() {
        let repo = DieselRepoMock::default();
        let state = state_with_repo(repo);
        let service = VerificationService::new(&state);

        let result = service.get_by_id(999);
        assert!(matches!(result, Err(RepoError::NotFound)));
    }

    #[test]
    fn list_all_returns_all_verifications() {
        let mut repo = DieselRepoMock::default();
        repo.verifications.insert(1, verification(1, 7, "VER-1"));
        repo.verifications.insert(2, verification(2, 8, "VER-2"));
        repo.verifications.insert(3, verification(3, 9, "VER-3"));
        let state = state_with_repo(repo);
        let service = VerificationService::new(&state);

        let items = service.list_all().unwrap();
        assert_eq!(items.len(), 3);
    }

    #[test]
    fn list_all_returns_empty_when_no_verifications() {
        let repo = DieselRepoMock::default();
        let state = state_with_repo(repo);
        let service = VerificationService::new(&state);

        let items = service.list_all().unwrap();
        assert_eq!(items.len(), 0);
    }

    #[test]
    fn create_and_update_reject_references_of_another_project() {
        use crate::models::VerificationStatus;
        let changes: [fn(&mut NewVerification); 3] = [
            |p| p.status_id = 2,
            |p| p.parent_id = Some(2),
            |p| p.verification_method_id = Some(2),
        ];
        for change in changes {
            let mut repo = DieselRepoMock::default();
            repo.verifications.insert(1, verification(1, 10, "VER-1"));
            repo.verifications.insert(2, verification(2, 20, "VER-2"));
            repo.verification_statuses.insert(
                2,
                VerificationStatus {
                    id: 2,
                    title: "Passed".into(),
                    description: String::new(),
                    tag: "P".into(),
                    project_id: 20,
                    is_system: false,
                    tag_color: None,
                    outcome: "passed".into(),
                },
            );
            repo.verification_methods.insert(
                2,
                VerificationMethod {
                    id: 2,
                    title: "Test".into(),
                    description: String::new(),
                    tag: "T".into(),
                    project_id: 20,
                },
            );
            let state = state_with_repo(repo);
            let service = VerificationService::new(&state);
            let mut payload = new_payload(10);
            change(&mut payload);
            assert!(matches!(
                service.create(&actor(), payload.clone()),
                Err(RepoError::CrossProjectViolation(_))
            ));
            assert!(matches!(
                service.update(&actor(), 1, payload),
                Err(RepoError::CrossProjectViolation(_))
            ));
            assert!(service.update(&actor(), 1, new_payload(10)).is_ok());
        }
    }

    #[test]
    fn author_and_reviewer_must_be_members_or_the_actor() {
        let mut repo = DieselRepoMock::default();
        let mut old = verification(1, 10, "VER-1");
        old.author_id = 9;
        old.reviewer_id = 9;
        repo.verifications.insert(1, old);
        let state = state_with_repo(repo);
        let service = VerificationService::new(&state);

        let mut payload = new_payload(10);
        payload.author_id = 9;
        assert!(matches!(
            service.create(&actor(), payload.clone()),
            Err(RepoError::BadInput(_))
        ));
        payload.reviewer_id = 9;
        service
            .update(&actor(), 1, payload.clone())
            .expect("unchanged people");
        payload.reviewer_id = 8;
        assert!(matches!(
            service.update(&actor(), 1, payload),
            Err(RepoError::BadInput(_))
        ));
    }
}
