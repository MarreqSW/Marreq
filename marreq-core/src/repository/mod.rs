// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Marreq

pub mod cache;
pub mod cache_middleware;
pub mod diesel_repo;
// Make mock available for both unit tests and integration tests
// This module is only used in test code and does not affect production builds
pub mod diesel_repo_mock;
pub mod discussions;
pub mod errors;

pub use cache::*;
pub use cache_middleware::CacheRepository;
pub use diesel_repo::*;

use crate::models::*;
use errors::RepoError;
use rocket::async_trait;
use rocket::tokio::task;
use std::collections::BTreeSet;
use std::sync::{Arc, RwLock};

/// Longest retention the log cleanup accepts, in days (100 years).
pub const MAX_LOG_RETENTION_DAYS: i64 = 36_500;

/// The moment before which the log cleanup deletes. Checked here as well as in
/// the API: an out-of-range date would panic while the repository is locked.
pub(crate) fn log_cleanup_cutoff(days: i64) -> Result<chrono::NaiveDateTime, RepoError> {
    if !(1..=MAX_LOG_RETENTION_DAYS).contains(&days) {
        return Err(RepoError::BadInput(format!(
            "days must be between 1 and {MAX_LOG_RETENTION_DAYS}"
        )));
    }
    Ok(chrono::Utc::now().naive_utc() - chrono::Duration::days(days))
}

pub trait UserRepository {
    fn get_users_all(&self) -> Result<Vec<User>, RepoError>;
    fn get_user_by_id(&self, user_id: i32) -> Result<User, RepoError>;
    /// The user as stored now, never from a cache: to decide what they may do.
    fn get_user_uncached(&self, user_id: i32) -> Result<User, RepoError> {
        self.get_user_by_id(user_id)
    }
    fn get_user_by_username(&self, uname: &str) -> Result<Option<User>, RepoError>;

    fn insert_user(&mut self, new: &NewUser) -> Result<i32, RepoError>;
    fn update_user_password(&mut self, user_id: i32, new_hash: &str) -> Result<(), RepoError>;
    fn update_user_last_login(
        &mut self,
        user_id: i32,
        at: chrono::NaiveDateTime,
    ) -> Result<(), RepoError>;
    fn update_user(&mut self, user_data: &NewUser) -> Result<bool, RepoError>;
    fn update_user_without_password(&mut self, user_data: &UpdateUser) -> Result<bool, RepoError>;
    fn delete_user(&mut self, user_id: i32) -> Result<User, RepoError>;

    /// Look up a user by (case-insensitive) email address. Used by the
    /// Cloud-mode forgot-password flow.
    fn get_user_by_email(&self, email: &str) -> Result<Option<User>, RepoError>;

    /// Set the `email_verified` flag on a user. Cloud-only.
    fn set_user_email_verified(&mut self, user_id: i32, verified: bool) -> Result<(), RepoError>;
}

/// Persistence operations for federated identities. The database unique
/// constraint remains the final authority for `(issuer, subject)` ownership.
pub trait ExternalIdentityRepository {
    fn get_identity(&self, issuer: &str, subject: &str) -> Result<Option<UserIdentity>, RepoError>;
    fn get_identities_for_user(&self, user_id: i32) -> Result<Vec<UserIdentity>, RepoError>;
    fn insert_identity(&mut self, identity: &NewUserIdentity) -> Result<i32, RepoError>;
    fn touch_identity_login(
        &mut self,
        id: i32,
        now: chrono::NaiveDateTime,
    ) -> Result<(), RepoError>;
    fn delete_identity(&mut self, id: i32, user_id: i32) -> Result<bool, RepoError>;
    /// Serialize unlink decisions for an account and delete only when another
    /// currently usable authentication method remains.
    fn delete_identity_preserving_login(
        &mut self,
        id: i32,
        user_id: i32,
        auth_config: &crate::auth::AuthConfig,
    ) -> Result<String, RepoError>;
}

/// Personal / shared workspaces (Cloud-only data, dormant in Server mode).
pub trait WorkspacesRepository {
    fn insert_workspace(&mut self, new: &NewWorkspace) -> Result<i32, RepoError>;
    fn get_workspace_by_id(&self, id: i32) -> Result<Workspace, RepoError>;
    fn get_workspace_by_slug(&self, slug: &str) -> Result<Option<Workspace>, RepoError>;
    fn get_personal_workspace_for_user(&self, user_id: i32)
    -> Result<Option<Workspace>, RepoError>;
}

/// Single-use email tokens for verification + password reset (Cloud-only).
pub trait EmailTokensRepository {
    /// Number of the user's tokens for `purpose`, used or not, that expire after `now`.
    fn count_unexpired_email_tokens(
        &self,
        user_id: i32,
        purpose: &str,
        now: chrono::NaiveDateTime,
    ) -> Result<i64, RepoError>;
    fn insert_email_token(&mut self, new: &NewEmailToken) -> Result<i32, RepoError>;
    fn find_email_token_by_hash(&self, token_hash: &str) -> Result<Option<EmailToken>, RepoError>;
    fn mark_email_token_used(&mut self, id: i32) -> Result<(), RepoError>;
    /// Use up reset token `id` and give its user the new password. All or
    /// nothing, this also deletes the user's sessions and uses up their other
    /// reset tokens. `NotFound` if the token was already used.
    fn reset_password_with_token(&mut self, id: i32, new_hash: &str) -> Result<(), RepoError>;
}

/// API token lookup for headless auth (e.g. MCP). Returns user and optional project scope.
pub trait ApiTokensRepository {
    fn get_user_by_token_hash(&self, token_hash: &str) -> Result<(User, Option<i32>), RepoError>;
    fn update_api_token_last_used_at(&mut self, token_hash: &str) -> Result<(), RepoError>;
}

pub trait DelegatedOAuthRepository {
    fn insert_oauth_client(&mut self, client: &NewOAuthClient) -> Result<(), RepoError>;
    fn get_oauth_client(&self, client_id: &str) -> Result<OAuthClient, RepoError>;
    fn upsert_oauth_grant(&mut self, grant: &NewOAuthGrant) -> Result<OAuthGrant, RepoError>;
    fn get_oauth_grant(&self, grant_id: i32) -> Result<OAuthGrant, RepoError>;
    fn list_oauth_grants(&self, user_id: i32) -> Result<Vec<(OAuthGrant, OAuthClient)>, RepoError>;
    fn revoke_oauth_grant(
        &mut self,
        grant_id: i32,
        user_id: i32,
        now: chrono::NaiveDateTime,
    ) -> Result<bool, RepoError>;
    fn insert_oauth_code(&mut self, code: &NewOAuthAuthorizationCode) -> Result<(), RepoError>;
    fn get_oauth_code(&self, code_hash: &str) -> Result<OAuthAuthorizationCode, RepoError>;
    fn consume_oauth_code_and_insert_tokens(
        &mut self,
        code_hash: &str,
        access: &NewOAuthAccessToken,
        refresh: &NewOAuthRefreshToken,
        now: chrono::NaiveDateTime,
    ) -> Result<bool, RepoError>;
    fn get_oauth_access_token(
        &self,
        token_hash: &str,
    ) -> Result<(OAuthAccessToken, OAuthGrant, User), RepoError>;
    fn get_oauth_refresh_token(
        &self,
        token_hash: &str,
    ) -> Result<(OAuthRefreshToken, OAuthGrant), RepoError>;
    fn rotate_oauth_refresh_token(
        &mut self,
        old_hash: &str,
        new_access: &NewOAuthAccessToken,
        new_refresh: &NewOAuthRefreshToken,
        now: chrono::NaiveDateTime,
    ) -> Result<bool, RepoError>;
    fn revoke_oauth_refresh_family(
        &mut self,
        family_id: &str,
        now: chrono::NaiveDateTime,
    ) -> Result<(), RepoError>;
    fn touch_oauth_access(
        &mut self,
        token_hash: &str,
        grant_id: i32,
        now: chrono::NaiveDateTime,
    ) -> Result<(), RepoError>;
}

#[derive(Debug, Clone, PartialEq)]
pub enum IdempotencyClaim {
    Acquired,
    Replay(serde_json::Value),
    Pending,
    PayloadConflict,
}

pub trait IdempotencyRepository {
    #[allow(clippy::too_many_arguments)]
    fn claim_idempotency(
        &mut self,
        _user_id: i32,
        _principal_key: &str,
        _target_key: &str,
        _operation: &str,
        _key: &str,
        _request_hash: &str,
        _now: chrono::NaiveDateTime,
    ) -> Result<IdempotencyClaim, RepoError> {
        Err(RepoError::BadInput(
            "idempotency storage unavailable".into(),
        ))
    }
    fn complete_idempotency(
        &mut self,
        _user_id: i32,
        _principal_key: &str,
        _target_key: &str,
        _operation: &str,
        _key: &str,
        _response: &serde_json::Value,
    ) -> Result<(), RepoError> {
        Err(RepoError::BadInput(
            "idempotency storage unavailable".into(),
        ))
    }
    fn release_idempotency(
        &mut self,
        _user_id: i32,
        _principal_key: &str,
        _target_key: &str,
        _operation: &str,
        _key: &str,
    ) -> Result<(), RepoError> {
        Err(RepoError::BadInput(
            "idempotency storage unavailable".into(),
        ))
    }
}

/// The session limits as points in time (see [`crate::auth::session_config`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SessionCutoffs {
    pub now: chrono::NaiveDateTime,
    /// Sessions created at or before this are past the absolute limit.
    pub created_after: chrono::NaiveDateTime,
    /// Sessions last seen at or before this are idle-expired (`None`: no idle limit).
    pub seen_after: Option<chrono::NaiveDateTime>,
}

impl SessionCutoffs {
    /// Whether a session row is still within every limit.
    pub fn allows(&self, session: &Session) -> bool {
        session.expires_at > self.now
            && session.created_at > self.created_after
            && self
                .seen_after
                .is_none_or(|seen| session.last_seen_at > seen)
    }
}

/// Server-side authenticated sessions backed by `sessions(token_hash, user_id, ...)`.
///
/// The cookie carries a 256-bit base64url **raw** token; the SHA-256 of that
/// token is the primary key here.  The flow is:
///
/// 1. login → `create_session(user_id, token_hash, expires_at, ua, ip)` and
///    set the cookie to the raw token;
/// 2. each request → `find_active_session(token_hash, cutoffs)`, and
///    `touch_session` at most once per throttle interval (best-effort);
/// 3. logout (single device) → `delete_session(token_hash)`;
/// 4. logout-everywhere / `delete_user_sessions(user_id)`; password
///    change → `change_password_and_end_sessions`.
///
/// `find_active_session` returns only sessions within every limit of
/// [`SessionCutoffs`] (absolute and idle; issue #285).
pub trait SessionRepository {
    fn create_session(&mut self, new: &NewSession) -> Result<(), RepoError>;
    fn find_active_session(
        &self,
        token_hash: &str,
        cutoffs: &SessionCutoffs,
    ) -> Result<Option<Session>, RepoError>;
    /// Set `last_seen_at = now` if it is older than `older_than` (a conditional
    /// write, so concurrent requests do not all write). Returns whether it did.
    fn touch_session(
        &mut self,
        token_hash: &str,
        now: chrono::NaiveDateTime,
        older_than: chrono::NaiveDateTime,
    ) -> Result<bool, RepoError>;
    fn delete_session(&mut self, token_hash: &str) -> Result<(), RepoError>;
    fn delete_user_sessions(&mut self, user_id: i32) -> Result<(), RepoError>;
    /// Change the password and delete all of the user's sessions, or neither.
    fn change_password_and_end_sessions(
        &mut self,
        user_id: i32,
        new_hash: &str,
    ) -> Result<(), RepoError>;
    /// Delete sessions past any limit of `cutoffs`.  Idempotent.
    fn purge_expired_sessions(&mut self, cutoffs: &SessionCutoffs) -> Result<usize, RepoError>;
}

/// Approval a new version takes instead of draft.
///
/// Set by the configurable requirement workflow when a move or an edit lands
/// the requirement in a state that carries approval.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct VersionApproval {
    pub state: String,
    pub approved_by: Option<i32>,
    pub approved_at: Option<chrono::NaiveDateTime>,
    pub reviewed_by: Option<i32>,
    pub reviewed_at: Option<chrono::NaiveDateTime>,
}

/// The snapshot a writer used to prepare a new version.
pub struct RequirementUpdateGuard {
    pub version_id: Option<i32>,
    pub approval_state: Option<String>,
    /// Approval of the new version; `None` keeps the default (draft).
    pub new_version_approval: Option<VersionApproval>,
}

impl RequirementUpdateGuard {
    pub(crate) fn check(
        &self,
        version_id: Option<i32>,
        approval_state: &str,
    ) -> Result<(), RepoError> {
        if self.version_id != version_id
            || self
                .approval_state
                .as_deref()
                .is_some_and(|state| !state.eq_ignore_ascii_case(approval_state))
        {
            return Err(RepoError::Conflict(
                "The requirement version or approval state changed. Review the current requirement before saving again.".into(),
            ));
        }
        Ok(())
    }
}

/// One save of a verification and, optionally, of its requirement links.
pub struct VerificationChange<'a> {
    pub id: i32,
    pub new: &'a NewVerification,
    /// The requirements it covers from now on; `None` leaves the links alone.
    pub requirement_ids: Option<&'a [i32]>,
    /// The values the client started from; a difference is a conflict.
    pub expected: Option<&'a NewVerification>,
    /// The links the client started from; a difference is a conflict.
    pub expected_requirement_ids: Option<&'a [i32]>,
    pub actor_id: i32,
}

impl VerificationChange<'_> {
    pub(crate) fn check(
        &self,
        current: &Verification,
        linked: impl IntoIterator<Item = i32>,
    ) -> Result<(), RepoError> {
        let same_values = self.expected.is_none_or(|e| {
            e.reference_code == current.reference_code
                && e.name == current.name
                && e.description == current.description
                && e.source == current.source
                && e.status_id == current.status_id
                && e.parent_id == current.parent_id
                && e.verification_method_id == current.verification_method_id
                && e.author_id == current.author_id
                && e.reviewer_id == current.reviewer_id
        });
        let same_links = self.expected_requirement_ids.is_none_or(|ids| {
            ids.iter().copied().collect::<BTreeSet<_>>() == linked.into_iter().collect()
        });
        if same_values && same_links {
            return Ok(());
        }
        Err(RepoError::Conflict(
            "Someone changed this verification or its links. Reload it and make your changes again."
                .into(),
        ))
    }
}

pub trait RequirementsRepository {
    fn get_requirement_by_id(&self, requirement_id: i32) -> Result<Requirement, RepoError>;
    fn get_requirements_all(&self) -> Result<Vec<Requirement>, RepoError>;
    fn get_requirements_by_project(&self, project_id: i32) -> Result<Vec<Requirement>, RepoError>;

    /// Filtered list with same semantics as metrics; ordered by reference_code (empty last), then id.
    /// `custom_field_filters`: optional list of (field_id, value) to AND-filter by custom field values.
    #[allow(clippy::too_many_arguments)]
    fn get_requirements_by_project_filtered_paginated(
        &self,
        project_id: i32,
        status_filter: Option<i32>,
        verification_filter: Option<i32>,
        category_filter: Option<i32>,
        applicability_filter: Option<i32>,
        custom_field_filters: Option<&[(i32, String)]>,
        limit: i64,
        offset: i64,
    ) -> Result<Vec<Requirement>, RepoError>;

    fn get_verification_method_ids_for_requirement(
        &self,
        requirement_id: i32,
    ) -> Result<Vec<i32>, RepoError>;
    /// Verification method IDs for a specific requirement version (for diff).
    fn get_verification_method_ids_for_version(
        &self,
        version_id: i32,
    ) -> Result<Vec<i32>, RepoError>;
    fn get_requirement_ids_by_verification_method(
        &self,
        verification_method_id: i32,
    ) -> Result<Vec<i32>, RepoError>;
    fn set_requirement_verification_methods(
        &mut self,
        requirement_id: i32,
        verification_method_ids: &[i32],
    ) -> Result<(), RepoError>;

    fn insert_new_requirement(&mut self, new: &NewRequirement) -> Result<i32, RepoError>;
    fn create_requirement_atomic(
        &mut self,
        new: &NewRequirement,
        verification_method_ids: &[i32],
        custom_fields: Option<&[CustomFieldValueInput]>,
        parent_links: &[NewRequirementVersionLink],
        actor_id: i32,
        mcp_idempotency_identity: Option<&str>,
    ) -> Result<i32, RepoError>;
    fn edit_requirement(&mut self, new: &NewRequirement) -> Result<bool, RepoError>;
    #[allow(clippy::too_many_arguments)]
    fn update_requirement_atomic(
        &mut self,
        requirement_id: i32,
        new: &NewRequirement,
        verification_method_ids: &[i32],
        custom_fields: Option<&[CustomFieldValueInput]>,
        parent_links: Option<&[NewRequirementVersionLink]>,
        suspect_reason: &str,
        actor_id: i32,
        guard: Option<&RequirementUpdateGuard>,
    ) -> Result<Requirement, RepoError>;
    fn delete_requirement(&mut self, requirement_id: i32) -> Result<Requirement, RepoError>;
    fn update_requirement(&mut self, requirement_id: i32) -> Result<(), RepoError>;

    /// List all versions for a requirement (newest first).
    fn list_requirement_versions(
        &self,
        requirement_id: i32,
    ) -> Result<Vec<RequirementVersion>, RepoError>;
    /// Fetch a single version by id (any requirement).
    fn get_requirement_version_by_id(
        &self,
        version_id: i32,
    ) -> Result<RequirementVersion, RepoError>;

    /// Set approval state of a requirement version (draft→reviewed, reviewed→approved).
    /// Returns the updated version. When transitioning to approved, sets approved_by and approved_at.
    fn set_requirement_version_approval(
        &mut self,
        version_id: i32,
        new_state: &str,
        approved_by_user_id: i32,
    ) -> Result<RequirementVersion, RepoError>;
}

pub trait VerificationsRepository {
    fn get_verification_by_id(&self, verification_id: i32) -> Result<Verification, RepoError>;
    fn get_verifications_all(&self) -> Result<Vec<Verification>, RepoError>;
    fn get_verifications_by_project(&self, project_id: i32)
    -> Result<Vec<Verification>, RepoError>;
    fn get_requirements_for_verification(
        &self,
        verification_id: i32,
    ) -> Result<Vec<Requirement>, RepoError>;
    fn get_verifications_for_requirement(
        &self,
        requirement_id: i32,
    ) -> Result<Vec<Verification>, RepoError>;
    /// Verifications linked to the requirement that are currently marked suspect (impacted by requirement changes).
    fn get_impacted_verifications_for_requirement(
        &self,
        requirement_id: i32,
    ) -> Result<Vec<Verification>, RepoError>;

    fn insert_verification(&mut self, new: &NewVerification) -> Result<i32, RepoError>;
    fn insert_verification_idempotent(
        &mut self,
        new: &NewVerification,
        mcp_idempotency_identity: Option<&str>,
    ) -> Result<i32, RepoError>;
    fn edit_verification(&mut self, new: &NewVerification) -> Result<bool, RepoError>;
    /// Check and save a [`VerificationChange`] as a whole, or nothing of it.
    /// Records who changed the status, if it changes.
    fn save_verification(&mut self, change: &VerificationChange<'_>) -> Result<(), RepoError>;
    fn delete_verification(&mut self, verification_id: i32) -> Result<Verification, RepoError>;
    fn update_verification_requirement_links(
        &mut self,
        verification_id: i32,
        requirement_ids: &[i32],
    ) -> Result<(), RepoError>;

    /// Record which project reviewer last changed verification status (after `status_id` update).
    fn record_verification_status_audit(
        &mut self,
        verification_id: i32,
        actor_id: i32,
    ) -> Result<(), RepoError>;
}

pub trait LookupRepository {
    fn get_requirement_status_all(&self) -> Result<Vec<RequirementStatus>, RepoError>;
    fn get_requirement_status_by_project(
        &self,
        project_id: i32,
    ) -> Result<Vec<RequirementStatus>, RepoError>;
    fn get_requirement_status_by_id(&self, status_id: i32) -> Result<RequirementStatus, RepoError>;

    fn get_verification_status_all(&self) -> Result<Vec<VerificationStatus>, RepoError>;
    fn get_verification_status_by_project(
        &self,
        project_id: i32,
    ) -> Result<Vec<VerificationStatus>, RepoError>;
    fn get_verification_status_by_id(
        &self,
        status_id: i32,
    ) -> Result<VerificationStatus, RepoError>;

    fn get_categories_all(&self) -> Result<Vec<Category>, RepoError>;
    fn get_categories_by_project(&self, project_id: i32) -> Result<Vec<Category>, RepoError>;
    fn get_category_by_id(&self, category_id: i32) -> Result<Category, RepoError>;

    fn get_applicability_all(&self) -> Result<Vec<Applicability>, RepoError>;
    fn get_applicability_by_id(&self, applicability_id: i32) -> Result<Applicability, RepoError>;
    fn get_applicability_by_project(
        &self,
        project_id: i32,
    ) -> Result<Vec<Applicability>, RepoError>;

    fn get_verification_methods_all(&self) -> Result<Vec<VerificationMethod>, RepoError>;
    fn get_verification_method_by_id(
        &self,
        verification_method_id: i32,
    ) -> Result<VerificationMethod, RepoError>;
    fn get_verification_methods_by_project(
        &self,
        project_id: i32,
    ) -> Result<Vec<VerificationMethod>, RepoError>;

    fn create_requirement_status(&mut self, new: &NewRequirementStatus) -> Result<i32, RepoError>;
    fn create_verification_status(&mut self, new: &NewVerificationStatus)
    -> Result<i32, RepoError>;
    fn update_requirement_status(
        &mut self,
        id: i32,
        payload: &NewRequirementStatus,
    ) -> Result<bool, RepoError>;
    fn delete_requirement_status(&mut self, id: i32) -> Result<RequirementStatus, RepoError>;
    fn update_verification_status(
        &mut self,
        id: i32,
        payload: &NewVerificationStatus,
    ) -> Result<bool, RepoError>;
    fn delete_verification_status(&mut self, id: i32) -> Result<VerificationStatus, RepoError>;

    fn insert_new_verification_method(
        &mut self,
        new: &NewVerificationMethod,
    ) -> Result<i32, RepoError>;
    fn edit_verification_method(&mut self, new: &NewVerificationMethod) -> Result<bool, RepoError>;
    fn delete_verification_method(
        &mut self,
        verification_method_id: i32,
    ) -> Result<VerificationMethod, RepoError>;
    fn insert_new_category(&mut self, new: &NewCategory) -> Result<i32, RepoError>;
    fn edit_category(&mut self, new: &NewCategory) -> Result<bool, RepoError>;
    fn delete_category(&mut self, category_id: i32) -> Result<Category, RepoError>;

    fn insert_new_applicability(&mut self, new: &NewApplicability) -> Result<i32, RepoError>;
    fn edit_applicability(&mut self, new: &NewApplicability) -> Result<bool, RepoError>;
    fn delete_applicability(&mut self, applicability_id: i32) -> Result<Applicability, RepoError>;
}

pub trait GroupsRepository {
    fn get_groups_all(&self) -> Result<Vec<Group>, RepoError>;
    fn get_group_by_id(&self, group_id: i32) -> Result<Group, RepoError>;
    fn get_group_by_slug(&self, slug: &str) -> Result<Group, RepoError>;

    fn insert_new_group(&mut self, new: &NewGroupRow) -> Result<i32, RepoError>;
    fn edit_group(&mut self, group_id: i32, update: &UpdateGroup) -> Result<bool, RepoError>;
    fn delete_group(&mut self, group_id: i32) -> Result<Group, RepoError>;

    /// List all projects belonging to a group.
    fn get_projects_by_group(&self, group_id: i32) -> Result<Vec<Project>, RepoError>;
}

pub trait GroupMembersRepository {
    fn get_members_by_group(&self, group_id: i32) -> Result<Vec<GroupMember>, RepoError>;
    fn get_groups_for_user(&self, user_id: i32) -> Result<Vec<GroupMember>, RepoError>;

    fn add_group_member(&mut self, new: &NewGroupMember) -> Result<(), RepoError>;
    fn update_group_member_role(
        &mut self,
        group_id: i32,
        user_id: i32,
        role: i32,
    ) -> Result<(), RepoError>;
    fn remove_group_member(&mut self, group_id: i32, user_id: i32) -> Result<(), RepoError>;
}

pub trait ProjectsRepository {
    fn get_projects_all(&self) -> Result<Vec<Project>, RepoError>;
    fn get_project_by_id(&self, project_id: i32) -> Result<Project, RepoError>;
    fn get_project_by_slug(&self, slug: &str) -> Result<Project, RepoError>;
    fn get_project_by_user_namespace_and_slug(
        &self,
        username: &str,
        slug: &str,
    ) -> Result<Project, RepoError>;
    fn get_project_by_group_namespace_and_slug(
        &self,
        group_slug: &str,
        slug: &str,
    ) -> Result<Project, RepoError>;

    fn insert_new_project(&mut self, new: &NewProjectRow) -> Result<i32, RepoError>;
    fn edit_project(&mut self, project_id: i32, update: &UpdateProject) -> Result<bool, RepoError>;
    /// Archive (`Some` time and user) or unarchive (`None`, `None`) the
    /// project (issue #381). `NotFound` for an unknown project.
    fn set_project_archived(
        &mut self,
        project_id: i32,
        archived_at: Option<chrono::NaiveDateTime>,
        archived_by: Option<i32>,
    ) -> Result<(), RepoError>;
    /// Delete the project and everything in it (issue #349), in one
    /// transaction. Baselines and locked saved views go too. Audit log rows
    /// are kept with `project_id` cleared.
    fn delete_project(&mut self, project_id: i32) -> Result<ProjectPurge, RepoError>;
}

/// What [`ProjectsRepository::delete_project`] removed.
#[derive(Debug, Clone)]
pub struct ProjectPurge {
    pub project: Project,
    pub requirements: i64,
    pub verifications: i64,
    pub baselines: i64,
    pub attachments: i64,
    /// Distinct attachment file hashes the project used; the caller removes
    /// the files nothing else references.
    pub attachment_blobs: Vec<String>,
}

pub trait ProjectMembersRepository {
    fn get_members_by_project(&self, project_id: i32) -> Result<Vec<ProjectMember>, RepoError>;
    fn get_projects_for_user(&self, user_id: i32) -> Result<Vec<ProjectMember>, RepoError>;

    fn add_project_member(&mut self, new: &NewProjectMember) -> Result<(), RepoError>;
    fn update_project_member_role(
        &mut self,
        project_id: i32,
        user_id: i32,
        role: i32,
    ) -> Result<(), RepoError>;
    fn remove_project_member(&mut self, project_id: i32, user_id: i32) -> Result<(), RepoError>;
    /// Whether the project is archived (issue #381). An unknown project is not.
    fn project_is_archived(&self, project_id: i32) -> Result<bool, RepoError>;
}

/// Users designated as reviewers for a project (status / approval gates).
pub trait ProjectReviewersRepository {
    fn is_project_reviewer(&self, project_id: i32, user_id: i32) -> Result<bool, RepoError>;
    fn list_project_reviewer_ids(&self, project_id: i32) -> Result<Vec<i32>, RepoError>;
    fn replace_project_reviewers(
        &mut self,
        project_id: i32,
        user_ids: &[i32],
    ) -> Result<(), RepoError>;
}

pub trait MatrixRepository {
    fn get_matrix_by_project(&self, project_id: i32) -> Result<Vec<MatrixLink>, RepoError>;
    fn insert_new_matrix_item(&mut self, new: &NewMatrixLink) -> Result<(), RepoError>;
    /// Mark all traceability links for a requirement as suspect (e.g. after requirement update or approval).
    /// Returns project IDs of affected links so callers can invalidate caches.
    fn mark_links_suspect_for_requirement(
        &mut self,
        requirement_id: i32,
        reason: &str,
        triggering_version_id: Option<i32>,
        triggering_user_id: Option<i32>,
    ) -> Result<Vec<i32>, RepoError>;
    /// Clear suspect flag for one link; records user and timestamp.
    /// Returns (link existed and was updated, project_id of the link if updated) for cache invalidation.
    fn clear_suspect(
        &mut self,
        req_id: i32,
        verification_id: i32,
        cleared_by_user_id: i32,
    ) -> Result<(bool, Option<i32>), RepoError>;
}

pub trait CustomFieldRepository {
    fn list_custom_field_definitions_by_project(
        &self,
        project_id: i32,
    ) -> Result<Vec<CustomFieldDefinition>, RepoError>;
    fn get_custom_field_definition_by_id(
        &self,
        id: i32,
    ) -> Result<CustomFieldDefinition, RepoError>;
    fn create_custom_field_definition(
        &mut self,
        project_id: i32,
        payload: &CustomFieldDefinitionPayload,
    ) -> Result<i32, RepoError>;
    fn update_custom_field_definition(
        &mut self,
        id: i32,
        payload: &CustomFieldDefinitionPayload,
    ) -> Result<(), RepoError>;
    /// Returns number of requirement versions that have a value for this field (for "in use" warning).
    fn count_requirement_versions_using_field(&self, field_id: i32) -> Result<i64, RepoError>;
    fn delete_custom_field_definition(&mut self, id: i32) -> Result<(), RepoError>;

    fn get_custom_field_values_for_version(
        &self,
        version_id: i32,
    ) -> Result<Vec<CustomFieldValueDisplay>, RepoError>;
    fn set_custom_field_values_for_version(
        &mut self,
        version_id: i32,
        values: &[(i32, Option<String>)],
    ) -> Result<(), RepoError>;
}

pub trait BaselineRepository {
    /// Create an immutable baseline: snapshot current requirement_versions and matrix for the project.
    fn create_baseline(
        &mut self,
        project_id: i32,
        created_by: i32,
        payload: &crate::models::NewBaseline,
    ) -> Result<crate::models::Baseline, RepoError>;

    fn list_baselines_by_project(
        &self,
        project_id: i32,
    ) -> Result<Vec<crate::models::Baseline>, RepoError>;

    fn get_baseline_by_id(&self, baseline_id: i32) -> Result<crate::models::Baseline, RepoError>;

    /// Requirements as at baseline time (built from baseline_requirements + requirement_versions + requirements).
    fn get_requirements_for_baseline(
        &self,
        baseline_id: i32,
    ) -> Result<Vec<Requirement>, RepoError>;

    /// Version id of a requirement as stored in the baseline, if present.
    fn get_baseline_requirement_version_id(
        &self,
        baseline_id: i32,
        requirement_id: i32,
    ) -> Result<Option<i32>, RepoError>;

    fn get_baseline_traceability(
        &self,
        baseline_id: i32,
    ) -> Result<Vec<crate::models::BaselineTraceability>, RepoError>;

    /// Verifications as at baseline time (from snapshot).
    fn get_verifications_for_baseline(
        &self,
        baseline_id: i32,
    ) -> Result<Vec<crate::models::BaselineVerification>, RepoError>;
}

pub trait SavedViewRepository {
    fn list_saved_views_for_user(
        &self,
        project_id: i32,
        user_id: i32,
    ) -> Result<Vec<crate::models::SavedView>, RepoError>;
    fn get_saved_view_by_id(&self, id: i32) -> Result<crate::models::SavedView, RepoError>;
    fn create_saved_view(
        &mut self,
        project_id: i32,
        owner_id: i32,
        payload: &crate::models::SavedViewPayload,
    ) -> Result<crate::models::SavedView, RepoError>;
    fn update_saved_view(
        &mut self,
        id: i32,
        payload: &crate::models::SavedViewPayload,
    ) -> Result<crate::models::SavedView, RepoError>;
    fn delete_saved_view(&mut self, id: i32) -> Result<(), RepoError>;
    fn lock_saved_view(&mut self, id: i32) -> Result<(), RepoError>;
}

/// Storage used by a project's attachments. Each distinct file (by hash) is
/// counted once, whether it is attached live or only kept by a baseline.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct StorageUsage {
    pub used_bytes: i64,
    /// Part of `used_bytes` taken by deleted files that baselines still keep.
    pub retained_by_baselines_bytes: i64,
}

/// Outcome of [`AttachmentsRepository::create_attachment_within_quota`].
#[derive(Debug, Clone, PartialEq)]
pub enum QuotaCheck {
    Created(Attachment),
    /// Nothing was inserted: the new file would take the project past its quota.
    Exceeded {
        used_bytes: i64,
    },
}

pub trait AttachmentsRepository {
    /// Live (not deleted) attachments of one requirement or verification, oldest first.
    fn list_attachments(
        &self,
        project_id: i32,
        entity_type: &str,
        entity_id: i32,
    ) -> Result<Vec<Attachment>, RepoError>;
    /// One attachment, including soft-deleted ones.
    fn get_attachment(&self, id: i32) -> Result<Attachment, RepoError>;
    /// Insert the row unless the file is new to the project and would exceed
    /// `quota_bytes`. Concurrent uploads to the same project are serialised.
    fn create_attachment_within_quota(
        &mut self,
        new: &NewAttachment,
        quota_bytes: i64,
    ) -> Result<QuotaCheck, RepoError>;
    fn soft_delete_attachment(&mut self, id: i32) -> Result<Attachment, RepoError>;
    /// Soft-delete every live attachment of an entity (used when it is deleted).
    fn soft_delete_attachments_for_entity(
        &mut self,
        project_id: i32,
        entity_type: &str,
        entity_id: i32,
    ) -> Result<Vec<Attachment>, RepoError>;
    /// Hard-delete a soft-deleted row when no baseline keeps it. Returns the
    /// hash when no row references that file any more, so the caller can
    /// remove it from the blob store.
    fn purge_attachment_if_unreferenced(&mut self, id: i32) -> Result<Option<String>, RepoError>;
    /// Whether any attachment row (in any project) references this file.
    fn attachment_blob_in_use(&self, sha256: &str) -> Result<bool, RepoError>;
    fn project_storage_usage(&self, project_id: i32) -> Result<StorageUsage, RepoError>;
    /// Per-project override, if an instance admin set one.
    fn get_project_storage_quota(&self, project_id: i32) -> Result<Option<i64>, RepoError>;
    /// Set (`Some`) or clear (`None`) the per-project override.
    fn set_project_storage_quota(
        &mut self,
        project_id: i32,
        quota_bytes: Option<i64>,
        updated_by: i32,
    ) -> Result<(), RepoError>;
    /// Attachments recorded in a baseline, including ones deleted since.
    fn list_baseline_attachments(&self, baseline_id: i32) -> Result<Vec<Attachment>, RepoError>;
}

pub trait LogRepository {
    fn insert_log(&mut self, new: &NewLog) -> Result<(), RepoError>;
    fn get_logs_recent(&self, limit: i64) -> Result<Vec<Log>, RepoError>;
    fn get_logs_by_entity(&self, entity_type: &str, entity_id: i32) -> Result<Vec<Log>, RepoError>;
    /// Filtered instance-wide audit log (newest first) plus total matching rows.
    fn get_logs_filtered(&self, query: &LogListQuery) -> Result<(Vec<Log>, i64), RepoError>;
    fn cleanup_logs(&mut self, days: i64) -> Result<usize, RepoError>;
    /// Aggregate counts over the rows matching `query` (`limit`/`offset` are ignored):
    /// total, per UTC day, and the `top` action types and users by count.
    fn get_log_stats(&self, query: &LogListQuery, top: i64) -> Result<LogStats, RepoError>;
}

/// Aggregates returned by [`LogRepository::get_log_stats`].
///
/// `by_day` only contains days with at least one event, oldest first; `by_action`
/// and `by_user` are sorted by count (descending), then key, and capped at `top`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LogStats {
    pub total: i64,
    /// Distinct users with at least one matching event (not capped by `top`).
    pub active_users: i64,
    pub by_day: Vec<(chrono::NaiveDate, i64)>,
    pub by_action: Vec<(String, i64)>,
    pub by_user: Vec<(i32, i64)>,
}

/// Filters for [`LogRepository::get_logs_filtered`]. Empty options are ignored.
#[derive(Debug, Clone, Default)]
pub struct LogListQuery {
    pub entity_type: Option<String>,
    pub entity_id: Option<i32>,
    pub user_id: Option<i32>,
    pub action_type: Option<String>,
    pub project_id: Option<i32>,
    pub since: Option<chrono::NaiveDateTime>,
    pub until: Option<chrono::NaiveDateTime>,
    pub limit: i64,
    pub offset: i64,
}

pub trait RequirementCommentsRepository {
    fn insert_requirement_comment(
        &mut self,
        new: &NewRequirementComment,
    ) -> Result<RequirementComment, RepoError>;
    /// List comments for a requirement. If `version_id` is Some, return only comments
    /// for that version or requirement-level (version_id NULL). Order: created_at ASC.
    fn list_comments_by_requirement(
        &self,
        requirement_id: i32,
        version_id: Option<i32>,
    ) -> Result<Vec<RequirementComment>, RepoError>;
}

pub trait RequirementVersionLinksRepository {
    fn list_links_by_source_version(
        &self,
        source_version_id: i32,
    ) -> Result<Vec<RequirementVersionLink>, RepoError>;
    fn list_links_by_target_version(
        &self,
        target_version_id: i32,
    ) -> Result<Vec<RequirementVersionLink>, RepoError>;
    fn list_links_by_project(
        &self,
        project_id: i32,
        source_version_id: Option<i32>,
        target_version_id: Option<i32>,
        link_type: Option<&str>,
    ) -> Result<Vec<RequirementVersionLink>, RepoError>;
    fn insert_requirement_version_link(
        &mut self,
        new: &NewRequirementVersionLink,
    ) -> Result<RequirementVersionLink, RepoError>;
    fn delete_requirement_version_link(
        &mut self,
        link_id: i32,
    ) -> Result<RequirementVersionLink, RepoError>;
    /// Delete all links where source_version_id = the given id (e.g. to replace parent set).
    fn delete_requirement_version_links_by_source_version(
        &mut self,
        source_version_id: i32,
    ) -> Result<Vec<RequirementVersionLink>, RepoError>;
    fn get_requirement_version_link_by_id(
        &self,
        link_id: i32,
    ) -> Result<RequirementVersionLink, RepoError>;
    /// Requirement id for each of the given version ids (unknown ids are omitted).
    fn requirement_ids_for_versions(
        &self,
        version_ids: &[i32],
    ) -> Result<std::collections::HashMap<i32, i32>, RepoError>;
}

pub trait NotificationRepository {
    fn insert_notification(&mut self, new: &NewNotification) -> Result<i32, RepoError>;
    fn get_notifications_for_user(
        &self,
        user_id: i32,
        limit: i64,
        unread_only: bool,
    ) -> Result<Vec<Notification>, RepoError>;
    fn count_unread_notifications(&self, user_id: i32) -> Result<i64, RepoError>;
    fn mark_notification_read(&mut self, id: i32, user_id: i32) -> Result<bool, RepoError>;
    fn mark_all_read(&mut self, user_id: i32) -> Result<usize, RepoError>;
    fn get_notification_preferences(
        &self,
        user_id: i32,
    ) -> Result<Vec<NotificationPreference>, RepoError>;
    fn upsert_notification_preference(
        &mut self,
        pref: &NewNotificationPreference,
    ) -> Result<(), RepoError>;
    fn delete_notification_preference(
        &mut self,
        user_id: i32,
        project_id: i32,
    ) -> Result<(), RepoError>;
    fn get_project_subscribers(
        &self,
        project_id: i32,
    ) -> Result<Vec<NotificationPreference>, RepoError>;
}

/// Saved report templates (issue #354).
pub trait ReportTemplateRepository {
    fn list_report_templates(&self, project_id: i32) -> Result<Vec<ReportTemplate>, RepoError>;
    fn get_report_template(&self, id: i32) -> Result<ReportTemplate, RepoError>;
    /// `Duplicate` when the owner already has a template with that name.
    fn create_report_template(
        &mut self,
        template: &ReportTemplateWrite,
    ) -> Result<ReportTemplate, RepoError>;
    fn update_report_template(
        &mut self,
        id: i32,
        template: &ReportTemplateWrite,
    ) -> Result<ReportTemplate, RepoError>;
    fn delete_report_template(&mut self, id: i32) -> Result<(), RepoError>;
}

/// Use cases (issue #398): the artifact, its immutable versions and its one
/// working draft.
pub trait UseCasesRepository {
    fn list_use_cases_by_project(&self, project_id: i32) -> Result<Vec<UseCase>, RepoError>;
    /// `RepoError::NotFound` if there is no such use case.
    fn get_use_case(&self, id: i32) -> Result<UseCase, RepoError>;
    /// Every reference code used in the project, to suggest the next one.
    fn list_use_case_codes(&self, project_id: i32) -> Result<Vec<String>, RepoError>;
    /// Create the use case and its first draft in one transaction.
    /// `RepoError::Duplicate` if the code is taken in the project.
    fn create_use_case(
        &mut self,
        new: &NewUseCase,
        draft_document: &serde_json::Value,
    ) -> Result<(UseCase, UseCaseDraft), RepoError>;
    /// Delete the use case with its versions and draft; `false` if absent.
    fn delete_use_case(&mut self, id: i32) -> Result<bool, RepoError>;

    /// Versions of one use case, newest first.
    fn list_use_case_versions(&self, use_case_id: i32) -> Result<Vec<UseCaseVersion>, RepoError>;
    fn get_use_case_version(&self, version_id: i32) -> Result<UseCaseVersion, RepoError>;
    /// The current version of every use case of the project that has one.
    fn list_current_use_case_versions(
        &self,
        project_id: i32,
    ) -> Result<Vec<UseCaseVersion>, RepoError>;
    /// Move a version to `reviewed` or `approved`, following
    /// [`crate::status_enums::ApprovalState::can_transition_to`].
    fn set_use_case_version_approval(
        &mut self,
        version_id: i32,
        new_state: &str,
        user_id: i32,
    ) -> Result<UseCaseVersion, RepoError>;

    fn get_use_case_draft(&self, use_case_id: i32) -> Result<Option<UseCaseDraft>, RepoError>;
    fn list_use_case_drafts_by_project(
        &self,
        project_id: i32,
    ) -> Result<Vec<UseCaseDraft>, RepoError>;
    /// Write the draft if its revision is still `base_revision` (`None`: only
    /// if there is no draft yet), and return it with the next revision.
    /// `Ok(None)` when the draft moved on in the meantime.
    fn save_use_case_draft(
        &mut self,
        use_case_id: i32,
        base_revision: Option<i32>,
        base_version_id: Option<i32>,
        document: &serde_json::Value,
        user_id: i32,
    ) -> Result<Option<UseCaseDraft>, RepoError>;
    /// Discard the draft; `false` if there was none.
    fn delete_use_case_draft(&mut self, use_case_id: i32) -> Result<bool, RepoError>;
    /// Turn the draft at `base_revision` into the next version, make it
    /// current and delete the draft, in one transaction. `Ok(None)` when the
    /// draft is gone or moved on.
    fn publish_use_case_draft(
        &mut self,
        base_revision: i32,
        version: &NewUseCaseVersion,
    ) -> Result<Option<UseCaseVersion>, RepoError>;

    // Links (issue #400).
    fn list_use_case_links(&self, use_case_id: i32) -> Result<Vec<UseCaseLink>, RepoError>;
    fn list_use_case_links_by_project(
        &self,
        project_id: i32,
    ) -> Result<Vec<UseCaseLink>, RepoError>;
    fn list_use_case_links_for_requirement(
        &self,
        requirement_id: i32,
    ) -> Result<Vec<UseCaseLink>, RepoError>;
    fn list_use_case_links_for_verification(
        &self,
        verification_id: i32,
    ) -> Result<Vec<UseCaseLink>, RepoError>;
    fn get_use_case_link(&self, id: i32) -> Result<UseCaseLink, RepoError>;
    /// `RepoError::Duplicate` when the same element already links that target.
    fn create_use_case_link(&mut self, new: &NewUseCaseLink) -> Result<UseCaseLink, RepoError>;
    fn delete_use_case_link(&mut self, id: i32) -> Result<bool, RepoError>;
    /// Clear the suspect flag and record `current_version_id` as the linked
    /// requirement version. `false` if the link was not suspect.
    fn clear_use_case_link_suspect(
        &mut self,
        id: i32,
        user_id: i32,
        current_version_id: Option<i32>,
    ) -> Result<bool, RepoError>;
    /// Delete the element links of a use case whose element is not in
    /// `keep`, and return them. Links to the whole use case stay.
    fn delete_use_case_links_outside(
        &mut self,
        use_case_id: i32,
        keep: &[String],
    ) -> Result<Vec<UseCaseLink>, RepoError>;

    // Comments (issue #401).
    /// Comments of a use case, oldest first, optionally only those of one
    /// version (and the ones on no version) or of one element.
    fn list_use_case_comments(
        &self,
        use_case_id: i32,
        version_id: Option<i32>,
        element_id: Option<&str>,
    ) -> Result<Vec<UseCaseComment>, RepoError>;
    fn create_use_case_comment(
        &mut self,
        new: &NewUseCaseComment,
    ) -> Result<UseCaseComment, RepoError>;

    // Baselines (issue #402); the snapshot is taken by `create_baseline`.
    fn list_baseline_use_cases(&self, baseline_id: i32) -> Result<Vec<BaselineUseCase>, RepoError>;
    fn list_baseline_use_case_links(
        &self,
        baseline_id: i32,
    ) -> Result<Vec<BaselineUseCaseLink>, RepoError>;
    /// Whether a baseline records this use case (it cannot be deleted then).
    fn use_case_in_baseline(&self, use_case_id: i32) -> Result<bool, RepoError>;
}

/// Verification control data for the VCD (issue #353): level, stage and
/// evidence per verification, and the compliance assessment per requirement.
pub trait VerificationControlRepository {
    fn get_verification_control(
        &self,
        verification_id: i32,
    ) -> Result<Option<VerificationControl>, RepoError>;
    fn list_verification_control_by_project(
        &self,
        project_id: i32,
    ) -> Result<Vec<VerificationControl>, RepoError>;
    /// Insert or replace the row of `control.verification_id`.
    fn upsert_verification_control(
        &mut self,
        control: &VerificationControl,
    ) -> Result<VerificationControl, RepoError>;
    fn get_requirement_compliance(
        &self,
        requirement_id: i32,
    ) -> Result<Option<RequirementCompliance>, RepoError>;
    fn list_requirement_compliance_by_project(
        &self,
        project_id: i32,
    ) -> Result<Vec<RequirementCompliance>, RepoError>;
    /// Insert or replace the assessment of `compliance.requirement_id`.
    fn set_requirement_compliance(
        &mut self,
        compliance: &RequirementCompliance,
    ) -> Result<RequirementCompliance, RepoError>;
    /// Remove the assessment; `false` if there was none.
    fn clear_requirement_compliance(&mut self, requirement_id: i32) -> Result<bool, RepoError>;
}

/// Stored requirement workflow of a project (see [`crate::requirement_workflow`]).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RequirementWorkflowRecord {
    pub project_id: i32,
    /// `false` when the project has no workflow row.
    pub enabled: bool,
    pub updated_at: Option<chrono::NaiveDateTime>,
    pub updated_by: Option<i32>,
    pub states: Vec<RequirementWorkflowStateRow>,
    pub transitions: Vec<RequirementWorkflowTransitionRow>,
}

/// A status to create or update when a workflow is saved.
#[derive(Debug, Clone, PartialEq)]
pub struct WorkflowStatusUpsert {
    /// Key used by the transitions of the same save.
    pub key: String,
    /// `None` creates a new (non-system) status.
    pub status_id: Option<i32>,
    pub title: String,
    pub tag: String,
    pub description: String,
    pub tag_color: Option<String>,
    pub approval_level: Option<String>,
    pub is_initial: bool,
    pub is_final: bool,
    pub requires_closed_out: bool,
    pub position: i32,
    pub canvas_x: Option<f32>,
    pub canvas_y: Option<f32>,
}

/// A transition to store, between two keys of the same save.
#[derive(Debug, Clone, PartialEq)]
pub struct WorkflowTransitionInsert {
    pub from_key: String,
    pub to_key: String,
    pub kind: String,
    pub label: String,
    pub reviewers_only: bool,
    pub requires_reason: bool,
    pub position: i32,
}

/// Everything a workflow save writes, applied in one transaction.
#[derive(Debug, Clone, PartialEq)]
pub struct RequirementWorkflowSave {
    pub enabled: bool,
    pub states: Vec<WorkflowStatusUpsert>,
    pub transitions: Vec<WorkflowTransitionInsert>,
    /// Statuses of the project to delete; a status still used by a version is refused.
    pub remove_status_ids: Vec<i32>,
}

pub trait RequirementWorkflowRepository {
    /// The project's workflow; an empty, disabled record when none was saved.
    fn get_requirement_workflow(
        &self,
        project_id: i32,
    ) -> Result<RequirementWorkflowRecord, RepoError>;
    /// Replace the project's workflow, creating, updating and deleting its
    /// statuses as described. Atomic: on error nothing is written.
    fn save_requirement_workflow(
        &mut self,
        project_id: i32,
        save: &RequirementWorkflowSave,
        actor_id: Option<i32>,
    ) -> Result<RequirementWorkflowRecord, RepoError>;
    /// Number of requirements whose current version is in each status of the project.
    fn count_requirements_by_status(
        &self,
        project_id: i32,
    ) -> Result<std::collections::HashMap<i32, i64>, RepoError>;
}

/// Rules of a project about who may approve (`project_approval_policies`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ApprovalPolicy {
    /// Whoever wrote a version of a requirement or use case cannot approve it.
    pub author_cannot_approve: bool,
}

pub trait ApprovalPolicyRepository {
    /// The project's rules; the default when none were saved.
    fn get_approval_policy(&self, project_id: i32) -> Result<ApprovalPolicy, RepoError>;
    fn save_approval_policy(
        &mut self,
        project_id: i32,
        policy: ApprovalPolicy,
        actor_id: i32,
    ) -> Result<(), RepoError>;
    /// Who counts as author of a requirement version: its `author_id` and the
    /// user who saved it, since any editor can change the first. Older versions
    /// and imported ones do not record the second.
    fn get_requirement_version_authors(&self, version_id: i32) -> Result<Vec<i32>, RepoError>;
}

pub trait Repository:
    ApiTokensRepository
    + DelegatedOAuthRepository
    + IdempotencyRepository
    + UserRepository
    + ExternalIdentityRepository
    + LookupRepository
    + RequirementsRepository
    + RequirementVersionLinksRepository
    + VerificationsRepository
    + GroupsRepository
    + GroupMembersRepository
    + ProjectsRepository
    + ProjectMembersRepository
    + ProjectReviewersRepository
    + MatrixRepository
    + CustomFieldRepository
    + BaselineRepository
    + SavedViewRepository
    + AttachmentsRepository
    + LogRepository
    + RequirementCommentsRepository
    + discussions::DiscussionRepository
    + NotificationRepository
    + WorkspacesRepository
    + EmailTokensRepository
    + SessionRepository
    + VerificationControlRepository
    + ReportTemplateRepository
    + UseCasesRepository
    + RequirementWorkflowRepository
    + ApprovalPolicyRepository
{
}

impl<T> Repository for T where
    T: ApiTokensRepository
        + DelegatedOAuthRepository
        + IdempotencyRepository
        + UserRepository
        + ExternalIdentityRepository
        + LookupRepository
        + RequirementsRepository
        + RequirementVersionLinksRepository
        + VerificationsRepository
        + GroupsRepository
        + GroupMembersRepository
        + ProjectsRepository
        + ProjectMembersRepository
        + ProjectReviewersRepository
        + MatrixRepository
        + CustomFieldRepository
        + BaselineRepository
        + SavedViewRepository
        + AttachmentsRepository
        + LogRepository
        + RequirementCommentsRepository
        + discussions::DiscussionRepository
        + NotificationRepository
        + WorkspacesRepository
        + EmailTokensRepository
        + SessionRepository
        + VerificationControlRepository
        + ReportTemplateRepository
        + UseCasesRepository
        + RequirementWorkflowRepository
        + ApprovalPolicyRepository
{
}

#[async_trait]
pub trait RepoLockExt<R>: Send + Sync {
    async fn async_read<F, T>(&self, f: F) -> Result<T, RepoError>
    where
        F: FnOnce(&R) -> Result<T, RepoError> + Send + 'static,
        T: Send + 'static;

    async fn async_write<F, T>(&self, f: F) -> Result<T, RepoError>
    where
        F: FnOnce(&mut R) -> Result<T, RepoError> + Send + 'static,
        T: Send + 'static;
}

#[async_trait]
impl<R> RepoLockExt<R> for Arc<RwLock<R>>
where
    R: Send + Sync + 'static,
{
    async fn async_read<F, T>(&self, f: F) -> Result<T, RepoError>
    where
        F: FnOnce(&R) -> Result<T, RepoError> + Send + 'static,
        T: Send + 'static,
    {
        let repo = Arc::clone(self);
        task::spawn_blocking(move || {
            let guard = repo
                .read()
                .map_err(|_| RepoError::Pool("repo lock poisoned".into()))?;
            f(&*guard)
        })
        .await
        .map_err(|_| RepoError::Pool("async task join error".into()))?
    }

    async fn async_write<F, T>(&self, f: F) -> Result<T, RepoError>
    where
        F: FnOnce(&mut R) -> Result<T, RepoError> + Send + 'static,
        T: Send + 'static,
    {
        let repo = Arc::clone(self);
        task::spawn_blocking(move || {
            let mut guard = repo
                .write()
                .map_err(|_| RepoError::Pool("repo lock poisoned".into()))?;
            f(&mut *guard)
        })
        .await
        .map_err(|_| RepoError::Pool("async task join error".into()))?
    }
}

#[cfg(test)]
mod tests {
    use super::{MatrixRepository, RepoError, RepoLockExt, RequirementsRepository};
    use crate::models::MatrixLink;
    use crate::repository::diesel_repo_mock::DieselRepoMock;
    use chrono::{NaiveDate, NaiveDateTime};
    use std::sync::{Arc, RwLock};

    fn test_datetime() -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2023, 1, 1)
            .unwrap()
            .and_hms_opt(12, 0, 0)
            .unwrap()
    }

    fn create_test_matrix() -> MatrixLink {
        MatrixLink {
            req_id: 1,
            verification_id: 1,
            creation_date: test_datetime(),
            project_id: 1,
            suspect: false,
            suspect_at: None,
            suspect_reason: None,
            cleared_by: None,
            cleared_at: None,
            triggering_version_id: None,
            triggering_user_id: None,
        }
    }

    fn block_on<F: std::future::Future>(f: F) -> F::Output {
        rocket::tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(f)
    }

    #[test]
    fn repo_lock_ext_async_read_join_error_on_panic() {
        let data: Arc<RwLock<i32>> = Arc::new(RwLock::new(42));
        let result: Result<i32, RepoError> =
            block_on(data.async_read(|_| -> Result<i32, RepoError> { panic!("test panic") }));
        assert!(result.is_err());
        let err = result.unwrap_err();
        match &err {
            RepoError::Pool(msg) => assert!(msg.contains("async task join error")),
            _ => panic!("expected Pool error, got {:?}", err),
        }
    }

    #[test]
    fn repo_lock_ext_async_write_join_error_on_panic() {
        let data: Arc<RwLock<i32>> = Arc::new(RwLock::new(42));
        let result: Result<(), RepoError> =
            block_on(data.async_write(|_| -> Result<(), RepoError> { panic!("test panic") }));
        assert!(result.is_err());
        let err = result.unwrap_err();
        match &err {
            RepoError::Pool(msg) => assert!(msg.contains("async task join error")),
            _ => panic!("expected Pool error, got {:?}", err),
        }
    }

    #[test]
    fn repo_lock_ext_async_read_poisoned_lock() {
        let data: Arc<RwLock<i32>> = Arc::new(RwLock::new(42));
        let data_clone = Arc::clone(&data);
        let _ = std::thread::spawn(move || {
            let _guard = data_clone.write().unwrap();
            panic!("poison");
        })
        .join();
        let result = block_on(data.async_read(|_| Ok::<i32, RepoError>(0)));
        assert!(result.is_err());
        let err = result.unwrap_err();
        match &err {
            RepoError::Pool(msg) => assert!(msg.contains("poisoned")),
            _ => panic!("expected Pool error, got {:?}", err),
        }
    }

    #[test]
    fn repo_lock_ext_async_write_poisoned_lock() {
        let data: Arc<RwLock<i32>> = Arc::new(RwLock::new(42));
        let data_clone = Arc::clone(&data);
        let _ = std::thread::spawn(move || {
            let _guard = data_clone.write().unwrap();
            panic!("poison");
        })
        .join();
        let result = block_on(data.async_write(|_| Ok::<(), RepoError>(())));
        assert!(result.is_err());
        let err = result.unwrap_err();
        match &err {
            RepoError::Pool(msg) => assert!(msg.contains("poisoned")),
            _ => panic!("expected Pool error, got {:?}", err),
        }
    }

    #[test]
    fn matrix_repository_mark_links_suspect_for_requirement() {
        let mut repo = DieselRepoMock::default();
        let mut link1 = create_test_matrix();
        link1.project_id = 7;
        repo.matrices.push(link1);
        let mut link2 = create_test_matrix();
        link2.req_id = 1;
        link2.verification_id = 2;
        link2.project_id = 7;
        repo.matrices.push(link2);
        let mut link3 = create_test_matrix();
        link3.req_id = 2;
        link3.verification_id = 1;
        link3.project_id = 8;
        repo.matrices.push(link3);

        let result =
            repo.mark_links_suspect_for_requirement(1, "Requirement updated", Some(1), Some(42));
        assert!(result.is_ok());
        let project_ids = result.unwrap();
        assert_eq!(project_ids.len(), 1);
        assert!(project_ids.contains(&7));

        let matrices = repo.get_matrix_by_project(7).unwrap();
        assert_eq!(matrices.len(), 2);
        for m in &matrices {
            if m.req_id == 1 {
                assert!(m.suspect, "link for req 1 should be suspect");
                assert_eq!(m.suspect_reason.as_deref(), Some("Requirement updated"));
            } else {
                assert!(!m.suspect);
            }
        }
    }

    #[test]
    fn matrix_repository_clear_suspect() {
        let mut repo = DieselRepoMock::default();
        let mut link = create_test_matrix();
        link.suspect = true;
        link.suspect_at = Some(test_datetime());
        link.suspect_reason = Some("Requirement updated".into());
        repo.matrices.push(link);

        let (ok, project_id) = repo.clear_suspect(1, 1, 42).unwrap();
        assert!(ok);
        assert_eq!(project_id, Some(1));

        let matrices = repo.get_matrix_by_project(1).unwrap();
        assert_eq!(matrices.len(), 1);
        assert!(!matrices[0].suspect);
        assert_eq!(matrices[0].cleared_by, Some(42));
        assert!(matrices[0].cleared_at.is_some());
    }

    #[test]
    fn matrix_repository_clear_suspect_returns_false_when_link_missing() {
        let mut repo = DieselRepoMock::default();
        let (ok, project_id) = repo.clear_suspect(99, 99, 1).unwrap();
        assert!(!ok);
        assert_eq!(project_id, None);
    }

    #[test]
    fn set_requirement_version_approval_marks_links_suspect() {
        use crate::models::{Requirement, RequirementVersion};
        let mut repo = DieselRepoMock::default();
        let version_id = 10;
        let req_id = 1;
        let project_id = 7;
        repo.requirement_versions.insert(
            version_id,
            RequirementVersion {
                id: version_id,
                requirement_id: req_id,
                title: "Req".into(),
                description: String::new(),
                status_id: 1,
                author_id: 1,
                reviewer_id: 1,
                category_id: 1,
                applicability_id: 1,
                justification: None,
                deadline_date: Some(test_datetime()),
                created_at: test_datetime(),
                approval_state: "draft".into(),
                approved_by: None,
                approved_at: None,
                reviewed_by: None,
                reviewed_at: None,
            },
        );
        repo.requirements.insert(
            req_id,
            Requirement {
                id: req_id,
                current_version_id: Some(version_id),
                same_as_current: None,
                title: "Req".into(),
                description: String::new(),
                status_id: 1,
                author_id: 1,
                reviewer_id: 1,
                reference_code: "R1".into(),
                category_id: 1,
                parent_id: None,
                creation_date: test_datetime(),
                update_date: test_datetime(),
                deadline_date: Some(test_datetime()),
                applicability_id: 1,
                justification: None,
                project_id,
                approval_state: "draft".into(),
                approved_by: None,
                approved_at: None,
                custom_fields: None,
            },
        );
        let mut link = create_test_matrix();
        link.req_id = req_id;
        link.verification_id = 1;
        link.project_id = project_id;
        link.suspect = false;
        repo.matrices.push(link);

        let _ = repo
            .set_requirement_version_approval(version_id, "reviewed", 42)
            .unwrap();

        let matrices = repo.get_matrix_by_project(project_id).unwrap();
        let req_link = matrices.iter().find(|m| m.req_id == req_id).unwrap();
        assert!(
            req_link.suspect,
            "approval transition should mark requirement's links suspect"
        );
        assert_eq!(
            req_link.suspect_reason.as_deref(),
            Some("Approval state changed")
        );
    }
}
