// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Marreq

//! Core database entities.
//!
//! These structures directly map to database tables and represent the persistent
//! state of the application.

use crate::logger::Loggable;
use crate::schema::*;
use crate::status_enums::ProjectStatus;
use diesel::prelude::*;
use serde::{Deserialize, Serialize};
use std::fmt;

/// Logical requirement container (id, project_id, stable_code, current_version_id).
/// Content lives in [`RequirementVersion`]; the "current" requirement view is built from this + current version.
#[derive(Serialize, Deserialize, Queryable, Selectable, Clone, Debug)]
#[diesel(table_name = crate::schema::requirements)]
pub struct RequirementContainer {
    pub id: i32,
    pub project_id: i32,
    pub stable_code: String,
    pub current_version_id: Option<i32>,
    pub first_created_at: chrono::NaiveDateTime,
}

/// A single immutable requirement version (content snapshot).
#[derive(Serialize, Deserialize, Queryable, Selectable, Clone, Debug)]
#[diesel(table_name = crate::schema::requirement_versions)]
#[diesel(check_for_backend(diesel::pg::Pg))]
pub struct RequirementVersion {
    pub id: i32,
    pub requirement_id: i32,
    pub title: String,
    pub description: String,
    pub status_id: i32,
    pub author_id: i32,
    pub reviewer_id: i32,
    pub category_id: i32,
    pub applicability_id: i32,
    pub justification: Option<String>,
    pub deadline_date: Option<chrono::NaiveDateTime>,
    pub created_at: chrono::NaiveDateTime,
    /// Approval workflow: draft | reviewed | approved
    pub approval_state: String,
    pub approved_by: Option<i32>,
    pub approved_at: Option<chrono::NaiveDateTime>,
    /// User who transitioned this version to reviewed (if applicable).
    pub reviewed_by: Option<i32>,
    pub reviewed_at: Option<chrono::NaiveDateTime>,
}

/// One custom field value as returned in requirement payloads (field_id, label, value).
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct CustomFieldValueDisplay {
    pub field_id: i32,
    pub label: String,
    pub value: Option<String>,
}

/// Current view of a requirement (logical id + current version content).
/// Built from [`RequirementContainer`] + current [`RequirementVersion`] for API/UI compatibility.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Requirement {
    pub id: i32,
    /// ID of the current requirement_version row (for version history UI).
    pub current_version_id: Option<i32>,
    /// When true (baseline view only), the baseline version is the same as current; hide "Diff vs current".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub same_as_current: Option<bool>,
    pub title: String,
    pub description: String,
    pub status_id: i32,
    pub author_id: i32,
    pub reviewer_id: i32,
    pub reference_code: String,
    pub category_id: i32,
    pub parent_id: Option<i32>,
    pub creation_date: chrono::NaiveDateTime,
    pub update_date: chrono::NaiveDateTime,
    pub deadline_date: Option<chrono::NaiveDateTime>,
    pub applicability_id: i32,
    pub justification: Option<String>,
    pub project_id: i32,
    /// Approval state of the current version (draft | reviewed | approved).
    pub approval_state: String,
    pub approved_by: Option<i32>,
    pub approved_at: Option<chrono::NaiveDateTime>,
    /// Project-scoped custom metadata (empty if none defined or no values).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub custom_fields: Option<Vec<CustomFieldValueDisplay>>,
}

impl Requirement {
    /// Set same_as_current (baseline context only). Chainable for builder-style.
    #[allow(dead_code)]
    pub fn with_same_as_current(mut self, same: bool) -> Self {
        self.same_as_current = Some(same);
        self
    }
}

/// Comment on a requirement (general) or a specific requirement version.
#[derive(Serialize, Deserialize, Queryable, Selectable, Clone, Debug)]
#[diesel(table_name = crate::schema::requirement_comments)]
pub struct RequirementComment {
    pub id: i32,
    pub requirement_id: i32,
    pub requirement_version_id: Option<i32>,
    pub author_id: i32,
    pub body: String,
    pub created_at: chrono::NaiveDateTime,
    pub revision: Option<i32>,
    pub updated_at: Option<chrono::NaiveDateTime>,
    pub deleted_at: Option<chrono::NaiveDateTime>,
}

/// New comment to insert (no id; created_at from DB default).
#[derive(Serialize, Deserialize, Insertable, Clone, Debug)]
#[diesel(table_name = crate::schema::requirement_comments)]
pub struct NewRequirementComment {
    pub requirement_id: i32,
    pub requirement_version_id: Option<i32>,
    pub author_id: i32,
    pub body: String,
    #[serde(skip)]
    pub mcp_idempotency_identity: Option<String>,
}

/// Link between a requirement version and a verification method (many-to-many).
#[derive(Serialize, Deserialize, Queryable, Insertable, Clone, Debug)]
#[diesel(table_name = crate::schema::requirement_version_verification_methods)]
pub struct RequirementVersionVerificationMethod {
    pub requirement_version_id: i32,
    pub verification_method_id: i32,
}

/// Typed link between two requirement versions (e.g. DERIVES_FROM, REFINES).
/// source_version_id = child, target_version_id = parent.
#[derive(Serialize, Deserialize, Queryable, Clone, Debug)]
#[diesel(table_name = crate::schema::requirement_version_links)]
pub struct RequirementVersionLink {
    pub id: i32,
    pub source_version_id: i32,
    pub target_version_id: i32,
    pub link_type: String,
    pub rationale: Option<String>,
    pub project_id: i32,
    pub created_at: chrono::NaiveDateTime,
    pub metadata: Option<serde_json::Value>,
}

/// Insertable row for a new requirement version link.
#[derive(Serialize, Deserialize, Insertable, Clone, Debug)]
#[diesel(table_name = crate::schema::requirement_version_links)]
pub struct NewRequirementVersionLink {
    pub source_version_id: i32,
    pub target_version_id: i32,
    pub link_type: String,
    pub rationale: Option<String>,
    pub project_id: i32,
    pub metadata: Option<serde_json::Value>,
}

/// Link between a requirement and a test in the traceability matrix.
/// Suspect state: when a requirement changes, links are marked suspect until reviewed.
#[derive(Serialize, Deserialize, Queryable, Clone, Debug)]
#[diesel(table_name = crate::schema::matrix)]
#[diesel(check_for_backend(diesel::pg::Pg))]
pub struct MatrixLink {
    pub req_id: i32,
    pub verification_id: i32,
    pub creation_date: chrono::NaiveDateTime,
    pub project_id: i32,
    pub suspect: bool,
    pub suspect_at: Option<chrono::NaiveDateTime>,
    pub suspect_reason: Option<String>,
    pub cleared_by: Option<i32>,
    pub cleared_at: Option<chrono::NaiveDateTime>,
    pub triggering_version_id: Option<i32>,
    pub triggering_user_id: Option<i32>,
}

/// Immutable project baseline (snapshot of requirement versions and traceability at creation time).
#[derive(Serialize, Deserialize, Queryable, Selectable, Clone, Debug)]
#[diesel(table_name = crate::schema::baselines)]
#[diesel(check_for_backend(diesel::pg::Pg))]
pub struct Baseline {
    pub id: i32,
    pub project_id: i32,
    pub name: String,
    pub description: Option<String>,
    pub created_at: chrono::NaiveDateTime,
    pub created_by: i32,
    pub source_saved_view_id: Option<i32>,
    pub source_view_definition: Option<serde_json::Value>,
}

/// Snapshot row: which requirement_version was in the baseline for each requirement.
#[derive(Serialize, Deserialize, Queryable, Selectable, Clone, Debug)]
#[diesel(table_name = crate::schema::baseline_requirements)]
pub struct BaselineRequirement {
    pub baseline_id: i32,
    pub requirement_id: i32,
    pub version_id: i32,
}

/// Snapshot row: requirement–verification traceability at baseline time.
#[derive(Serialize, Deserialize, Queryable, Clone, Debug)]
#[diesel(table_name = crate::schema::baseline_traceability)]
pub struct BaselineTraceability {
    pub baseline_id: i32,
    pub requirement_id: i32,
    pub verification_id: i32,
    pub suspect: bool,
    pub suspect_at: Option<chrono::NaiveDateTime>,
    pub suspect_reason: Option<String>,
}

/// Snapshot row: verification as at baseline time (denormalized copy).
#[derive(Serialize, Deserialize, Queryable, Clone, Debug)]
#[diesel(table_name = crate::schema::baseline_verifications)]
#[diesel(check_for_backend(diesel::pg::Pg))]
pub struct BaselineVerification {
    pub baseline_id: i32,
    pub verification_id: i32,
    pub name: String,
    pub reference_code: String,
    pub description: String,
    pub source: String,
    pub status_id: i32,
    pub parent_id: Option<i32>,
    pub project_id: i32,
    pub verification_method_id: Option<i32>,
    pub author_id: i32,
    pub reviewer_id: i32,
}

/// A system user that can access projects and manage requirements.
///
/// # Security Note
/// The `password_hash` field is protected with `#[serde(skip_serializing)]` to prevent
/// accidental exposure in API responses. Never remove this attribute without creating a
/// dedicated public DTO type that excludes sensitive fields.
///
/// When creating users via API, use [`UserCreateRequest`](crate::models::UserCreateRequest)
/// which accepts plain passwords and hashes them server-side.
#[derive(Serialize, Deserialize, Queryable, AsChangeset, Debug, Clone)]
pub struct User {
    pub id: i32,
    pub username: String,
    pub name: String,
    pub email: String,
    pub creation_date: chrono::NaiveDateTime,
    pub last_login: chrono::NaiveDateTime,
    #[serde(skip_serializing, default)]
    pub password_hash: Option<String>,
    pub is_admin: bool,
    /// Cloud-mode email-verification flag. Defaults to TRUE in the database so
    /// existing rows and Server-mode deployments behave as before.
    #[serde(default = "default_email_verified")]
    pub email_verified: bool,
}

/// An external account bound to a Marreq user. `(issuer, subject)` is the
/// authoritative identity; email and provider usernames are not identifiers.
#[derive(Queryable, Serialize, Deserialize, Debug, Clone)]
#[diesel(table_name = crate::schema::user_identities)]
pub struct UserIdentity {
    pub id: i32,
    pub user_id: i32,
    pub provider_key: String,
    pub issuer: String,
    pub subject: String,
    pub created_at: chrono::NaiveDateTime,
    pub last_login_at: Option<chrono::NaiveDateTime>,
}

#[derive(Queryable, Selectable, Serialize, Deserialize, Debug, Clone)]
#[diesel(table_name = crate::schema::oauth_clients)]
pub struct OAuthClient {
    pub client_id: String,
    pub name: String,
    pub redirect_uris: serde_json::Value,
    pub created_at: chrono::NaiveDateTime,
}

#[derive(Queryable, Selectable, Serialize, Deserialize, Debug, Clone)]
#[diesel(table_name = crate::schema::oauth_grants)]
pub struct OAuthGrant {
    pub id: i32,
    pub user_id: i32,
    pub client_id: String,
    pub scopes: Vec<String>,
    pub resource: String,
    pub created_at: chrono::NaiveDateTime,
    pub updated_at: chrono::NaiveDateTime,
    pub last_used_at: Option<chrono::NaiveDateTime>,
    pub revoked_at: Option<chrono::NaiveDateTime>,
}

#[derive(Queryable, Selectable, Debug, Clone)]
#[diesel(table_name = crate::schema::oauth_authorization_codes)]
pub struct OAuthAuthorizationCode {
    pub code_hash: String,
    pub grant_id: i32,
    pub client_id: String,
    pub redirect_uri: String,
    pub code_challenge: String,
    pub scopes: Vec<String>,
    pub resource: String,
    pub expires_at: chrono::NaiveDateTime,
    pub used_at: Option<chrono::NaiveDateTime>,
    pub created_at: chrono::NaiveDateTime,
}

#[derive(Queryable, Selectable, Debug, Clone)]
#[diesel(table_name = crate::schema::oauth_access_tokens)]
pub struct OAuthAccessToken {
    pub token_hash: String,
    pub grant_id: i32,
    pub client_id: String,
    pub scopes: Vec<String>,
    pub resource: String,
    pub expires_at: chrono::NaiveDateTime,
    pub created_at: chrono::NaiveDateTime,
    pub last_used_at: Option<chrono::NaiveDateTime>,
}

#[derive(Queryable, Selectable, Debug, Clone)]
#[diesel(table_name = crate::schema::oauth_refresh_tokens)]
pub struct OAuthRefreshToken {
    pub token_hash: String,
    pub family_id: String,
    pub grant_id: i32,
    pub client_id: String,
    pub scopes: Vec<String>,
    pub resource: String,
    pub expires_at: chrono::NaiveDateTime,
    pub created_at: chrono::NaiveDateTime,
    pub used_at: Option<chrono::NaiveDateTime>,
    pub revoked_at: Option<chrono::NaiveDateTime>,
    pub replaced_by_hash: Option<String>,
}

fn default_email_verified() -> bool {
    true
}

/// A verification (formerly test case) that can verify one or more requirements.
#[derive(Serialize, Deserialize, Queryable, Selectable, Clone, Debug)]
#[diesel(table_name = crate::schema::verifications)]
#[diesel(check_for_backend(diesel::pg::Pg))]
pub struct Verification {
    pub id: i32,
    pub name: String,
    pub reference_code: String,
    pub description: String,
    pub source: String,
    pub status_id: i32,
    pub parent_id: Option<i32>,
    pub project_id: i32,
    /// Project-scoped verification method (e.g. Test, Analysis, Review).
    pub verification_method_id: Option<i32>,
    pub author_id: i32,
    pub reviewer_id: i32,
    /// Last user (project reviewer) who changed verification status.
    pub status_set_by: Option<i32>,
    pub status_set_at: Option<chrono::NaiveDateTime>,
}

/// A group organizes multiple related projects under a shared container.
#[derive(Queryable, Serialize, Deserialize, Debug, Clone)]
#[diesel(table_name = crate::schema::groups)]
pub struct Group {
    pub id: i32,
    pub name: String,
    pub slug: String,
    pub description: Option<String>,
    pub owner_id: Option<i32>,
    pub created_at: chrono::NaiveDateTime,
    pub updated_at: chrono::NaiveDateTime,
}

/// Membership that links a user to a group with a specific role.
/// Roles: 1 = Owner, 2 = Maintainer, 3 = Contributor, 4 = Viewer
#[derive(Queryable, Serialize, Deserialize, Debug, Clone)]
#[diesel(table_name = crate::schema::group_members)]
#[diesel(primary_key(group_id, user_id))]
pub struct GroupMember {
    pub group_id: i32,
    pub user_id: i32,
    pub role: i32,
    pub created_at: chrono::NaiveDateTime,
    pub updated_at: chrono::NaiveDateTime,
}

/// A project groups a collection of requirements and tests.
#[derive(Queryable, Serialize, Deserialize, Debug, Clone)]
pub struct Project {
    pub id: i32,
    pub name: String,
    pub description: Option<String>,
    pub creation_date: Option<chrono::NaiveDateTime>,
    pub update_date: Option<chrono::NaiveDateTime>,
    pub status: ProjectStatus,
    pub owner_id: Option<i32>,
    pub slug: String,
    pub group_id: Option<i32>,
    /// When the project was archived (read-only for everyone; issue #381).
    #[serde(default)]
    pub archived_at: Option<chrono::NaiveDateTime>,
    /// Who archived it.
    #[serde(default)]
    pub archived_by: Option<i32>,
}

impl Project {
    pub fn is_archived(&self) -> bool {
        self.archived_at.is_some()
    }
}

/// Membership that links a user to a project with a specific role.
#[derive(Queryable, Serialize, Deserialize, Debug, Clone)]
#[diesel(table_name = crate::schema::project_members)]
#[diesel(primary_key(project_id, user_id))]
pub struct ProjectMember {
    pub project_id: i32,
    pub user_id: i32,
    pub role: i32,
    pub created_at: chrono::NaiveDateTime,
    pub updated_at: chrono::NaiveDateTime,
}

/// A single audit log entry describing a user action.
#[derive(Queryable, Serialize, Deserialize, Debug, Clone)]
pub struct Log {
    pub log_id: i32,
    #[serde(rename = "id")]
    #[diesel(column_name = id)]
    pub user_id: i32,
    pub action_type: String,
    pub entity_type: String,
    pub entity_id: Option<i32>,
    pub project_id: Option<i32>,
    pub old_values: Option<String>,
    pub new_values: Option<String>,
    pub description: Option<String>,
    pub ip_address: Option<String>,
    pub user_agent: Option<String>,
    pub created_at: chrono::NaiveDateTime,
}

/// Macro to define tagged entities with common structure.
macro_rules! define_tagged_entity {
    (
        $name:ident
    ) => {
        #[derive(Serialize, Deserialize, Queryable, Clone)]
        #[diesel(check_for_backend(diesel::pg::Pg))]
        pub struct $name {
            pub id: i32,
            pub title: String,
            pub description: String,
            pub tag: String,
            pub project_id: i32,
        }
    };
}

define_tagged_entity!(Category);
define_tagged_entity!(Applicability);

/// Requirement status with optional system flag (system statuses are immutable).
#[derive(Debug, Serialize, Deserialize, Queryable, Clone)]
#[diesel(check_for_backend(diesel::pg::Pg))]
pub struct RequirementStatus {
    pub id: i32,
    pub title: String,
    pub description: String,
    pub tag: String,
    pub project_id: i32,
    pub is_system: bool,
    pub tag_color: Option<String>,
}

/// Verification status with optional system flag (system statuses are immutable).
#[derive(Debug, Serialize, Deserialize, Queryable, Clone)]
#[diesel(table_name = crate::schema::verification_status)]
#[diesel(check_for_backend(diesel::pg::Pg))]
pub struct VerificationStatus {
    pub id: i32,
    pub title: String,
    pub description: String,
    pub tag: String,
    pub project_id: i32,
    pub is_system: bool,
    pub tag_color: Option<String>,
    /// What the status means for close-out: `passed`, `failed`, `in_progress`
    /// or `not_run` (see [`crate::status_enums::VerificationOutcome`]).
    #[serde(default = "crate::status_enums::default_outcome")]
    pub outcome: String,
}

/// A saved report template (issue #354). `definition` is a
/// [`crate::reports::definition::ReportDefinition`] as JSON.
#[derive(Debug, Serialize, Deserialize, Queryable, Clone, PartialEq)]
#[diesel(table_name = crate::schema::report_templates)]
#[diesel(check_for_backend(diesel::pg::Pg))]
pub struct ReportTemplate {
    pub id: i32,
    pub project_id: i32,
    pub owner_id: i32,
    pub name: String,
    pub report_type: String,
    pub visibility: String,
    pub definition: serde_json::Value,
    pub created_at: chrono::NaiveDateTime,
    pub updated_at: chrono::NaiveDateTime,
}

/// Insert / update payload for [`ReportTemplate`].
#[derive(Debug, Insertable, AsChangeset, Clone)]
#[diesel(table_name = crate::schema::report_templates)]
pub struct ReportTemplateWrite {
    pub project_id: i32,
    pub owner_id: i32,
    pub name: String,
    pub report_type: String,
    pub visibility: String,
    pub definition: serde_json::Value,
    pub updated_at: chrono::NaiveDateTime,
}

/// A use case (issue #398). Its content lives in [`UseCaseVersion`]s and, while
/// being edited, in one [`UseCaseDraft`].
#[derive(Debug, Serialize, Deserialize, Queryable, Clone, PartialEq)]
#[diesel(table_name = crate::schema::use_cases)]
#[diesel(check_for_backend(diesel::pg::Pg))]
pub struct UseCase {
    pub id: i32,
    pub project_id: i32,
    pub reference_code: String,
    pub current_version_id: Option<i32>,
    pub created_by: Option<i32>,
    pub created_at: chrono::NaiveDateTime,
    pub updated_at: chrono::NaiveDateTime,
}

#[derive(Debug, Insertable, Clone)]
#[diesel(table_name = crate::schema::use_cases)]
pub struct NewUseCase {
    pub project_id: i32,
    pub reference_code: String,
    pub created_by: Option<i32>,
}

/// An immutable, published version of a use case. `document` is a
/// [`crate::use_case_document::UseCaseDocument`] as JSON.
#[derive(Debug, Serialize, Deserialize, Queryable, Clone, PartialEq)]
#[diesel(table_name = crate::schema::use_case_versions)]
#[diesel(check_for_backend(diesel::pg::Pg))]
pub struct UseCaseVersion {
    pub id: i32,
    pub use_case_id: i32,
    pub version_number: i32,
    pub document: serde_json::Value,
    pub title: String,
    pub primary_actor: Option<String>,
    pub approval_state: String,
    pub reviewed_by: Option<i32>,
    pub reviewed_at: Option<chrono::NaiveDateTime>,
    pub approved_by: Option<i32>,
    pub approved_at: Option<chrono::NaiveDateTime>,
    pub change_note: Option<String>,
    pub created_by: Option<i32>,
    pub created_at: chrono::NaiveDateTime,
}

/// A version about to be published; the repository assigns the number.
#[derive(Debug, Clone)]
pub struct NewUseCaseVersion {
    pub use_case_id: i32,
    pub document: serde_json::Value,
    pub title: String,
    pub primary_actor: Option<String>,
    pub change_note: Option<String>,
    pub created_by: i32,
}

/// The shared working draft of a use case. `revision` grows by one on every
/// write; a write based on an older revision is refused.
#[derive(Debug, Serialize, Deserialize, Queryable, Clone, PartialEq)]
#[diesel(table_name = crate::schema::use_case_drafts)]
#[diesel(check_for_backend(diesel::pg::Pg))]
pub struct UseCaseDraft {
    pub use_case_id: i32,
    pub base_version_id: Option<i32>,
    pub document: serde_json::Value,
    pub revision: i32,
    pub updated_by: Option<i32>,
    pub updated_at: chrono::NaiveDateTime,
}

/// A traceability link from a use case, or one element of it, to a
/// requirement or a verification (issue #400).
#[derive(Debug, Serialize, Deserialize, Queryable, Clone, PartialEq)]
#[diesel(table_name = crate::schema::use_case_links)]
#[diesel(check_for_backend(diesel::pg::Pg))]
pub struct UseCaseLink {
    pub id: i32,
    pub project_id: i32,
    pub use_case_id: i32,
    /// A step or condition id of the use case document; `None` for the whole use case.
    pub element_id: Option<String>,
    pub requirement_id: Option<i32>,
    pub verification_id: Option<i32>,
    /// The requirement version the link was made or last cleared against.
    pub linked_requirement_version_id: Option<i32>,
    pub rationale: Option<String>,
    pub suspect: bool,
    pub suspect_at: Option<chrono::NaiveDateTime>,
    pub suspect_reason: Option<String>,
    pub triggering_version_id: Option<i32>,
    pub triggering_user_id: Option<i32>,
    pub cleared_by: Option<i32>,
    pub cleared_at: Option<chrono::NaiveDateTime>,
    pub created_by: Option<i32>,
    pub created_at: chrono::NaiveDateTime,
}

#[derive(Debug, Insertable, Clone)]
#[diesel(table_name = crate::schema::use_case_links)]
pub struct NewUseCaseLink {
    pub project_id: i32,
    pub use_case_id: i32,
    pub element_id: Option<String>,
    pub requirement_id: Option<i32>,
    pub verification_id: Option<i32>,
    pub linked_requirement_version_id: Option<i32>,
    pub rationale: Option<String>,
    pub created_by: Option<i32>,
}

/// A comment on a use case, optionally on one version and one
/// element of it (issue #401).
#[derive(Debug, Serialize, Deserialize, Queryable, Selectable, Clone, PartialEq)]
#[diesel(table_name = crate::schema::use_case_comments)]
#[diesel(check_for_backend(diesel::pg::Pg))]
pub struct UseCaseComment {
    pub id: i32,
    pub use_case_id: i32,
    pub use_case_version_id: Option<i32>,
    pub element_id: Option<String>,
    pub author_id: i32,
    pub body: String,
    pub created_at: chrono::NaiveDateTime,
    pub revision: Option<i32>,
    pub updated_at: Option<chrono::NaiveDateTime>,
    pub deleted_at: Option<chrono::NaiveDateTime>,
}

#[derive(Debug, Insertable, Clone)]
#[diesel(table_name = crate::schema::use_case_comments)]
pub struct NewUseCaseComment {
    pub use_case_id: i32,
    pub use_case_version_id: Option<i32>,
    pub element_id: Option<String>,
    pub author_id: i32,
    pub body: String,
    pub mcp_idempotency_identity: Option<String>,
}

/// The version of a use case recorded by a baseline (issue #402).
#[derive(Debug, Serialize, Deserialize, Queryable, Clone, PartialEq)]
#[diesel(table_name = crate::schema::baseline_use_cases)]
#[diesel(check_for_backend(diesel::pg::Pg))]
pub struct BaselineUseCase {
    pub baseline_id: i32,
    pub use_case_id: i32,
    pub version_id: i32,
}

/// A use case link as a baseline recorded it (issue #402).
#[derive(Debug, Serialize, Deserialize, Queryable, Clone, PartialEq)]
#[diesel(table_name = crate::schema::baseline_use_case_links)]
#[diesel(check_for_backend(diesel::pg::Pg))]
pub struct BaselineUseCaseLink {
    pub id: i32,
    pub baseline_id: i32,
    pub use_case_id: i32,
    pub element_id: Option<String>,
    pub requirement_id: Option<i32>,
    pub verification_id: Option<i32>,
    pub suspect: bool,
}

/// Level, stage and close-out evidence of one verification (issue #353).
#[derive(Debug, Serialize, Deserialize, Queryable, Insertable, AsChangeset, Clone, PartialEq)]
#[diesel(table_name = crate::schema::verification_control)]
#[diesel(check_for_backend(diesel::pg::Pg))]
#[diesel(treat_none_as_null = true)]
pub struct VerificationControl {
    pub verification_id: i32,
    pub project_id: i32,
    pub verification_level: Option<String>,
    pub verification_stage: Option<String>,
    pub evidence_reference: Option<String>,
    pub updated_by: Option<i32>,
    pub updated_at: chrono::NaiveDateTime,
}

/// A reviewer's compliance assessment of one requirement: `C`, `PC` or `NC`.
#[derive(Debug, Serialize, Deserialize, Queryable, Insertable, AsChangeset, Clone, PartialEq)]
#[diesel(table_name = crate::schema::requirement_compliance)]
#[diesel(check_for_backend(diesel::pg::Pg))]
#[diesel(treat_none_as_null = true)]
pub struct RequirementCompliance {
    pub requirement_id: i32,
    pub project_id: i32,
    pub compliance: String,
    pub note: Option<String>,
    pub set_by: Option<i32>,
    pub set_at: chrono::NaiveDateTime,
}

#[derive(Serialize, Deserialize, Queryable, Clone)]
#[diesel(table_name = crate::schema::verification_methods)]
#[diesel(check_for_backend(diesel::pg::Pg))]
pub struct VerificationMethod {
    pub id: i32,
    pub title: String,
    pub description: String,
    pub tag: String,
    pub project_id: i32,
}

/// Project-scoped custom field definition (label, type, optional enum values).
#[derive(Serialize, Deserialize, Queryable, Clone, Debug)]
#[diesel(table_name = crate::schema::custom_field_definitions)]
pub struct CustomFieldDefinition {
    pub id: i32,
    pub project_id: i32,
    pub label: String,
    pub field_type: String,
    pub enum_values: Option<serde_json::Value>,
    pub sort_order: i32,
    pub created_at: chrono::NaiveDateTime,
}

/// Project-scoped saved view (filters / sort / columns JSON definition).
#[derive(Serialize, Deserialize, Queryable, Selectable, Clone, Debug)]
#[diesel(table_name = crate::schema::saved_views)]
#[diesel(check_for_backend(diesel::pg::Pg))]
pub struct SavedView {
    pub id: i32,
    pub project_id: i32,
    pub owner_id: i32,
    pub name: String,
    pub description: Option<String>,
    pub visibility: String,
    pub definition: serde_json::Value,
    pub locked: bool,
    pub locked_at: Option<chrono::NaiveDateTime>,
    pub created_at: chrono::NaiveDateTime,
    pub updated_at: chrono::NaiveDateTime,
}

/// A file attached to a requirement or verification. The file itself lives in
/// the blob store under its `sha256`; soft-deleted rows stay while a baseline
/// references them.
#[derive(Serialize, Deserialize, Queryable, Selectable, Clone, Debug, PartialEq)]
#[diesel(table_name = crate::schema::attachments)]
#[diesel(check_for_backend(diesel::pg::Pg))]
pub struct Attachment {
    pub id: i32,
    pub project_id: i32,
    pub entity_type: String,
    pub entity_id: i32,
    pub sha256: String,
    pub size_bytes: i64,
    pub original_filename: String,
    pub content_type: String,
    pub uploaded_by: Option<i32>,
    pub created_at: chrono::NaiveDateTime,
    pub deleted_at: Option<chrono::NaiveDateTime>,
}

/// One stored custom field value per requirement version.
#[derive(Serialize, Deserialize, Queryable, Insertable, Clone, Debug)]
#[diesel(table_name = crate::schema::custom_field_values)]
pub struct CustomFieldValue {
    pub requirement_version_id: i32,
    pub custom_field_definition_id: i32,
    pub value: Option<String>,
}

/// Different categories of actions that can appear in the audit log.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ActionType {
    Create,
    Update,
    Delete,
    Login,
    Logout,
    Export,
    Import,
    StatusChange,
    Archive,
    Unarchive,
}

impl std::fmt::Display for ActionType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ActionType::Create => write!(f, "CREATE"),
            ActionType::Update => write!(f, "UPDATE"),
            ActionType::Delete => write!(f, "DELETE"),
            ActionType::Login => write!(f, "LOGIN"),
            ActionType::Logout => write!(f, "LOGOUT"),
            ActionType::Export => write!(f, "EXPORT"),
            ActionType::Import => write!(f, "IMPORT"),
            ActionType::StatusChange => write!(f, "STATUS_CHANGE"),
            ActionType::Archive => write!(f, "ARCHIVE"),
            ActionType::Unarchive => write!(f, "UNARCHIVE"),
        }
    }
}

impl ActionType {
    /// Human-friendly past tense description used in audit log messages.
    pub fn past_tense(self) -> &'static str {
        match self {
            ActionType::Create => "Created",
            ActionType::Update => "Updated",
            ActionType::Delete => "Deleted",
            ActionType::Login => "Logged in",
            ActionType::Logout => "Logged out",
            ActionType::Export => "Exported",
            ActionType::Import => "Imported",
            ActionType::StatusChange => "Changed status", // catch-all phrasing
            ActionType::Archive => "Archived",
            ActionType::Unarchive => "Unarchived",
        }
    }
}

/// Entities that can be referenced by a [`Log`] entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntityType {
    Group,
    Project,
    Requirement,
    Category,
    Applicability,
    User,
    MatrixLink,
    /// Verification (formerly test case) that verifies requirements.
    Verification,
    /// Verification method (e.g. Test, Analysis, Review) attached to requirement versions.
    VerificationMethod,
    Comment,
    Notification,
    /// File attached to a requirement or verification.
    Attachment,
    /// Saved report template (issue #354).
    ReportTemplate,
    /// Use case (issue #398).
    UseCase,
}

impl std::fmt::Display for EntityType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            EntityType::Group => write!(f, "GROUP"),
            EntityType::Project => write!(f, "PROJECT"),
            EntityType::Requirement => write!(f, "REQUIREMENT"),
            EntityType::Category => write!(f, "CATEGORY"),
            EntityType::Applicability => write!(f, "APPLICABILITY"),
            EntityType::User => write!(f, "USER"),
            EntityType::MatrixLink => write!(f, "MATRIX"),
            EntityType::Verification => write!(f, "VERIFICATION"),
            EntityType::VerificationMethod => write!(f, "VERIFICATION_METHOD"),
            EntityType::Comment => write!(f, "COMMENT"),
            EntityType::Notification => write!(f, "NOTIFICATION"),
            EntityType::Attachment => write!(f, "ATTACHMENT"),
            EntityType::ReportTemplate => write!(f, "REPORT_TEMPLATE"),
            EntityType::UseCase => write!(f, "USE_CASE"),
        }
    }
}

impl EntityType {
    /// Lowercase, human-oriented label for log descriptions.
    pub fn human_name(self) -> &'static str {
        match self {
            EntityType::Group => "group",
            EntityType::Project => "project",
            EntityType::Requirement => "requirement",
            EntityType::Category => "category",
            EntityType::Applicability => "applicability",
            EntityType::User => "user",
            EntityType::MatrixLink => "matrix",
            EntityType::Verification => "verification",
            EntityType::VerificationMethod => "verification method",
            EntityType::Comment => "comment",
            EntityType::Notification => "notification",
            EntityType::Attachment => "attachment",
            EntityType::ReportTemplate => "report template",
            EntityType::UseCase => "use case",
        }
    }
}

// Display implementations for entities.
// These provide minimal, text-based representations suitable for logging,
// debugging, or simple text output. HTML rendering should be handled by
// templates or view-layer helpers for better separation of concerns.
impl fmt::Display for Requirement {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "Requirement #{}: {}", self.id, self.title)
    }
}

impl fmt::Display for Category {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "Category: {}", self.title)
    }
}

impl fmt::Display for Applicability {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "Applicability: {}", self.title)
    }
}

impl fmt::Display for RequirementStatus {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "Status: {}", self.title)
    }
}

impl fmt::Display for MatrixLink {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(
            f,
            "Matrix: Req {} <-> Verification {}",
            self.req_id, self.verification_id
        )
    }
}

impl fmt::Display for Verification {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "Verification #{}: {}", self.id, self.name)
    }
}

// Loggable implementations
// This macro provides Loggable trait implementations for entity types.
// It handles two cases: entities with project_id (most common) and entities
// without project_id (only User and NewUser). The macro is kept simple since
// there are only these two patterns and they're unlikely to grow.
macro_rules! impl_loggable {
    // Special case: no project_id (used only for User entities)
    ($ty:ty, $entity:expr, $name:ident, no_project) => {
        impl Loggable for $ty {
            fn entity_type() -> EntityType {
                $entity
            }
            fn id(&self) -> i32 {
                self.id
            }
            fn project_id(&self) -> Option<i32> {
                None
            }
            fn display_name(&self) -> String {
                self.$name.clone()
            }
        }
    };

    // For types with a distinct `id` and `project_id` field
    ($ty:ty, $entity:expr, $project:ident, $name:ident) => {
        impl Loggable for $ty {
            fn entity_type() -> EntityType {
                $entity
            }
            fn id(&self) -> i32 {
                self.id
            }
            fn project_id(&self) -> Option<i32> {
                Some(self.$project)
            }
            fn display_name(&self) -> String {
                self.$name.clone()
            }
        }
    };
}

impl Loggable for Group {
    fn entity_type() -> EntityType {
        EntityType::Group
    }
    fn id(&self) -> i32 {
        self.id
    }
    fn project_id(&self) -> Option<i32> {
        None
    }
    fn display_name(&self) -> String {
        self.name.clone()
    }
}

impl_loggable!(Project, EntityType::Project, id, name);
impl_loggable!(Requirement, EntityType::Requirement, project_id, title);
impl_loggable!(Category, EntityType::Category, project_id, title);
impl_loggable!(Applicability, EntityType::Applicability, project_id, title);
impl_loggable!(Verification, EntityType::Verification, project_id, name);
impl_loggable!(
    VerificationMethod,
    EntityType::VerificationMethod,
    project_id,
    title
);
impl_loggable!(User, EntityType::User, username, no_project);
impl_loggable!(
    Attachment,
    EntityType::Attachment,
    project_id,
    original_filename
);

/// A user notification stored in the database.
#[derive(Queryable, Serialize, Deserialize, Debug, Clone)]
#[diesel(table_name = crate::schema::notifications)]
pub struct Notification {
    pub id: i32,
    pub user_id: i32,
    pub project_id: Option<i32>,
    pub notification_type: String,
    pub title: String,
    pub body: Option<String>,
    pub entity_type: Option<String>,
    pub entity_id: Option<i32>,
    pub actor_id: Option<i32>,
    pub read: bool,
    pub emailed: bool,
    pub created_at: chrono::NaiveDateTime,
}

/// Per-project notification subscription for a user.
#[derive(Queryable, Serialize, Deserialize, Debug, Clone)]
#[diesel(table_name = crate::schema::notification_preferences)]
pub struct NotificationPreference {
    pub id: i32,
    pub user_id: i32,
    pub project_id: i32,
    pub notify_in_app: bool,
    pub notify_email: bool,
}

/// A workspace (a.k.a. namespace) owned by a single user.
///
/// Cloud-mode deployments create one `personal` workspace per registered user
/// to provide GitLab-style isolation; in Server-mode this table is unused.
/// Future iterations may attach groups/projects to a `workspace_id` for
/// per-workspace query isolation; for now the workspace exists as a logical
/// container and is exposed via the registration response.
#[derive(Queryable, Serialize, Deserialize, Debug, Clone)]
#[diesel(table_name = crate::schema::workspaces)]
pub struct Workspace {
    pub id: i32,
    pub slug: String,
    pub name: String,
    pub owner_user_id: i32,
    pub kind: String,
    pub created_at: chrono::NaiveDateTime,
    pub updated_at: chrono::NaiveDateTime,
}

/// Single-use token sent by email for verification or password reset (Cloud-only).
///
/// `token_hash` stores a SHA-256 hex digest of the secret; the plain token is
/// only present in the verification URL emailed to the user.
#[derive(Queryable, Serialize, Deserialize, Debug, Clone)]
#[diesel(table_name = crate::schema::email_tokens)]
pub struct EmailToken {
    pub id: i32,
    pub user_id: i32,
    pub token_hash: String,
    pub purpose: String,
    pub expires_at: chrono::NaiveDateTime,
    pub used_at: Option<chrono::NaiveDateTime>,
    pub created_at: chrono::NaiveDateTime,
}

impl EmailToken {
    pub const PURPOSE_VERIFY_EMAIL: &'static str = "verify_email";
    pub const PURPOSE_RESET_PASSWORD: &'static str = "reset_password";
}

/// Server-side authenticated session.  The cookie carries the **raw** token;
/// we only store its SHA-256 hash so a database leak cannot be replayed as a
/// cookie (mirrors the [`EmailToken`] design).
///
/// Sessions are revocable by deleting the row (single-device logout) or
/// `WHERE user_id = …` (logout everywhere / password change).
#[derive(Queryable, Selectable, Serialize, Deserialize, Debug, Clone)]
#[diesel(table_name = crate::schema::sessions)]
pub struct Session {
    pub token_hash: String,
    pub user_id: i32,
    pub created_at: chrono::NaiveDateTime,
    pub expires_at: chrono::NaiveDateTime,
    pub last_seen_at: chrono::NaiveDateTime,
    pub user_agent: Option<String>,
    pub ip_addr: Option<String>,
}

#[derive(Insertable, Clone, Debug)]
#[diesel(table_name = crate::schema::sessions)]
pub struct NewSession {
    pub token_hash: String,
    pub user_id: i32,
    pub expires_at: chrono::NaiveDateTime,
    pub user_agent: Option<String>,
    pub ip_addr: Option<String>,
}

/// Workflow properties of a requirement status (`requirement_workflow_states`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Queryable, Selectable, Insertable)]
#[diesel(table_name = crate::schema::requirement_workflow_states)]
#[diesel(check_for_backend(diesel::pg::Pg))]
pub struct RequirementWorkflowStateRow {
    pub status_id: i32,
    pub project_id: i32,
    pub approval_level: Option<String>,
    pub is_initial: bool,
    pub is_final: bool,
    pub requires_closed_out: bool,
    pub position: i32,
    pub canvas_x: Option<f32>,
    pub canvas_y: Option<f32>,
}

/// A stored workflow transition (`requirement_workflow_transitions`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Queryable, Selectable)]
#[diesel(table_name = crate::schema::requirement_workflow_transitions)]
#[diesel(check_for_backend(diesel::pg::Pg))]
pub struct RequirementWorkflowTransitionRow {
    pub id: i32,
    pub project_id: i32,
    pub from_status_id: i32,
    pub to_status_id: i32,
    pub kind: String,
    pub label: String,
    pub reviewers_only: bool,
    pub requires_reason: bool,
    pub position: i32,
}
