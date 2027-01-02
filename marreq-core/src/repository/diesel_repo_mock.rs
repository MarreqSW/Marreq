// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Marreq

// This is just for testing purposes

use super::discussions::*;
use super::*;
use crate::models::{
    CustomFieldDefinition, CustomFieldDefinitionPayload, EmailToken, Group, GroupMember,
    NewEmailToken, NewGroupMember, NewGroupRow, NewRequirementComment, NewRequirementVersionLink,
    NewVerification, NewVerificationStatus, NewWorkspace, RequirementComment, RequirementVersion,
    RequirementVersionLink, UpdateGroup, Verification, VerificationStatus, Workspace,
};
use crate::namespaces::TAKEN_NAMESPACE_MESSAGE;
use crate::repository::errors::RepoError;
use chrono::{NaiveDate, NaiveDateTime};
use std::collections::HashMap;

pub struct DieselRepoMock {
    pub users: HashMap<i32, User>,
    pub statuses: HashMap<i32, RequirementStatus>,
    pub requirement_statuses: HashMap<i32, RequirementStatus>,
    pub verification_statuses: HashMap<i32, VerificationStatus>,
    pub verification_methods: HashMap<i32, VerificationMethod>,
    pub categories: HashMap<i32, Category>,
    pub applicability: HashMap<i32, Applicability>,
    pub requirements: HashMap<i32, Requirement>,
    /// (requirement_id, verification_method_id) pairs for current version (mock)
    pub requirement_verification_methods: Vec<(i32, i32)>,
    /// Version history for tests (version id -> RequirementVersion)
    pub requirement_versions: HashMap<i32, RequirementVersion>,
    /// Next version id when creating versions
    pub next_version_id: i32,
    pub verifications: HashMap<i32, Verification>,
    pub groups: HashMap<i32, Group>,
    pub group_members: Vec<GroupMember>,
    pub projects: HashMap<i32, Project>,
    pub matrices: Vec<MatrixLink>,
    pub project_members: Vec<ProjectMember>,
    /// project_id -> reviewer user ids
    pub project_reviewers: HashMap<i32, Vec<i32>>,
    pub logs: Vec<Log>,
    pub force_err: bool,
    pub baselines: Vec<crate::models::Baseline>,
    pub baseline_requirements: Vec<crate::models::BaselineRequirement>,
    pub baseline_traceability: Vec<crate::models::BaselineTraceability>,
    pub baseline_verifications: Vec<crate::models::BaselineVerification>,
    pub next_baseline_id: i32,
    pub custom_field_definitions: HashMap<i32, CustomFieldDefinition>,
    /// (requirement_version_id, custom_field_definition_id, value)
    pub custom_field_values: Vec<(i32, i32, Option<String>)>,
    pub next_custom_field_id: i32,
    pub requirement_comments: Vec<RequirementComment>,
    pub discussion_revisions: HashMap<(DiscussionKind, i32), Vec<CommentRevision>>,
    pub next_comment_id: i32,
    pub requirement_version_links: Vec<RequirementVersionLink>,
    pub next_link_id: i32,
    pub notifications: Vec<Notification>,
    pub next_notification_id: i32,
    pub notification_preferences: Vec<NotificationPreference>,
    pub next_notification_pref_id: i32,
    pub workspaces: Vec<Workspace>,
    pub next_workspace_id: i32,
    pub email_tokens: Vec<EmailToken>,
    pub next_email_token_id: i32,
    pub sessions: Vec<crate::models::entities::Session>,
    pub user_identities: Vec<UserIdentity>,
    pub next_user_identity_id: i32,
    pub saved_views: Vec<crate::models::SavedView>,
    pub next_saved_view_id: i32,
    pub attachments: Vec<crate::models::Attachment>,
    pub next_attachment_id: i32,
    /// (baseline_id, attachment_id)
    pub baseline_attachments: Vec<(i32, i32)>,
    /// project_id -> quota override in bytes
    pub project_storage_quotas: HashMap<i32, i64>,
    pub verification_controls: HashMap<i32, VerificationControl>,
    pub report_templates: Vec<ReportTemplate>,
    pub next_report_template_id: i32,
    pub requirement_compliance: HashMap<i32, RequirementCompliance>,
    pub use_cases: Vec<UseCase>,
    pub use_case_versions: Vec<UseCaseVersion>,
    pub use_case_drafts: Vec<UseCaseDraft>,
    pub use_case_links: Vec<UseCaseLink>,
    pub use_case_comments: Vec<UseCaseComment>,
    pub baseline_use_cases: Vec<BaselineUseCase>,
    pub baseline_use_case_links: Vec<BaselineUseCaseLink>,
    /// Shared by use cases and their versions.
    pub next_use_case_id: i32,
    pub oauth_clients: HashMap<String, OAuthClient>,
    pub oauth_grants: HashMap<i32, OAuthGrant>,
    pub oauth_codes: HashMap<String, OAuthAuthorizationCode>,
    pub oauth_access_tokens: HashMap<String, OAuthAccessToken>,
    pub oauth_refresh_tokens: HashMap<String, OAuthRefreshToken>,
    pub next_oauth_grant_id: i32,
    pub idempotency: HashMap<String, (String, Option<serde_json::Value>)>,
    /// token_hash -> (user_id, project_scope)
    pub api_tokens: HashMap<String, (i32, Option<i32>)>,
    pub requirement_workflows: HashMap<i32, super::RequirementWorkflowRecord>,
    pub approval_policies: HashMap<i32, super::ApprovalPolicy>,
    /// `requirement_versions.created_by`, by version id.
    pub version_writers: HashMap<i32, i32>,
    pub next_workflow_transition_id: i32,
}

fn epoch() -> NaiveDateTime {
    NaiveDate::from_ymd_opt(1970, 1, 1)
        .unwrap()
        .and_hms_opt(0, 0, 0)
        .unwrap()
}

fn version_created_at(version_id: i32) -> NaiveDateTime {
    epoch() + chrono::Duration::seconds(version_id as i64)
}

impl Default for DieselRepoMock {
    fn default() -> Self {
        Self {
            users: HashMap::new(),
            statuses: HashMap::new(),
            requirement_statuses: HashMap::new(),
            verification_statuses: HashMap::new(),
            verification_methods: HashMap::new(),
            categories: HashMap::new(),
            applicability: HashMap::new(),
            requirements: HashMap::new(),
            requirement_verification_methods: Vec::new(),
            requirement_versions: HashMap::new(),
            next_version_id: 1,
            verifications: HashMap::new(),
            groups: HashMap::new(),
            group_members: Vec::new(),
            projects: HashMap::new(),
            matrices: Vec::new(),
            project_members: Vec::new(),
            project_reviewers: HashMap::new(),
            logs: Vec::new(),
            force_err: false,
            baselines: Vec::new(),
            baseline_requirements: Vec::new(),
            baseline_traceability: Vec::new(),
            baseline_verifications: Vec::new(),
            next_baseline_id: 1,
            custom_field_definitions: HashMap::new(),
            custom_field_values: Vec::new(),
            next_custom_field_id: 1,
            requirement_comments: Vec::new(),
            discussion_revisions: HashMap::new(),
            next_comment_id: 1,
            requirement_version_links: Vec::new(),
            next_link_id: 1,
            notifications: Vec::new(),
            next_notification_id: 1,
            notification_preferences: Vec::new(),
            next_notification_pref_id: 1,
            oauth_clients: HashMap::new(),
            oauth_grants: HashMap::new(),
            oauth_codes: HashMap::new(),
            oauth_access_tokens: HashMap::new(),
            oauth_refresh_tokens: HashMap::new(),
            next_oauth_grant_id: 1,
            idempotency: HashMap::new(),
            api_tokens: HashMap::new(),
            workspaces: Vec::new(),
            next_workspace_id: 1,
            email_tokens: Vec::new(),
            next_email_token_id: 1,
            sessions: Vec::new(),
            user_identities: Vec::new(),
            next_user_identity_id: 1,
            saved_views: Vec::new(),
            next_saved_view_id: 1,
            attachments: Vec::new(),
            next_attachment_id: 1,
            baseline_attachments: Vec::new(),
            project_storage_quotas: HashMap::new(),
            verification_controls: HashMap::new(),
            report_templates: Vec::new(),
            next_report_template_id: 1,
            requirement_compliance: HashMap::new(),
            use_cases: Vec::new(),
            use_case_versions: Vec::new(),
            use_case_drafts: Vec::new(),
            use_case_links: Vec::new(),
            use_case_comments: Vec::new(),
            baseline_use_cases: Vec::new(),
            baseline_use_case_links: Vec::new(),
            next_use_case_id: 1,
            requirement_workflows: HashMap::new(),
            approval_policies: HashMap::new(),
            version_writers: HashMap::new(),
            next_workflow_transition_id: 1,
        }
    }
}

impl IdempotencyRepository for DieselRepoMock {
    fn claim_idempotency(
        &mut self,
        user_id: i32,
        principal_key: &str,
        target_key: &str,
        operation: &str,
        key: &str,
        request_hash: &str,
        _now: NaiveDateTime,
    ) -> Result<IdempotencyClaim, RepoError> {
        let storage_key = format!("{user_id}:{principal_key}:{target_key}:{operation}:{key}");
        match self.idempotency.get(&storage_key) {
            None => {
                self.idempotency
                    .insert(storage_key, (request_hash.into(), None));
                Ok(IdempotencyClaim::Acquired)
            }
            Some((stored_hash, _)) if stored_hash != request_hash => {
                Ok(IdempotencyClaim::PayloadConflict)
            }
            Some((_, Some(response))) => Ok(IdempotencyClaim::Replay(response.clone())),
            Some((_, None)) => Ok(IdempotencyClaim::Pending),
        }
    }
    fn complete_idempotency(
        &mut self,
        user_id: i32,
        principal_key: &str,
        target_key: &str,
        operation: &str,
        key: &str,
        response: &serde_json::Value,
    ) -> Result<(), RepoError> {
        let storage_key = format!("{user_id}:{principal_key}:{target_key}:{operation}:{key}");
        let stored = self
            .idempotency
            .get_mut(&storage_key)
            .ok_or(RepoError::NotFound)?;
        stored.1 = Some(response.clone());
        Ok(())
    }
    fn release_idempotency(
        &mut self,
        user_id: i32,
        principal_key: &str,
        target_key: &str,
        operation: &str,
        key: &str,
    ) -> Result<(), RepoError> {
        self.idempotency.remove(&format!(
            "{user_id}:{principal_key}:{target_key}:{operation}:{key}"
        ));
        Ok(())
    }
}

impl DelegatedOAuthRepository for DieselRepoMock {
    fn insert_oauth_client(&mut self, v: &NewOAuthClient) -> Result<(), RepoError> {
        if self.oauth_clients.contains_key(&v.client_id) {
            return Err(RepoError::Duplicate("client_id".into()));
        }
        self.oauth_clients.insert(
            v.client_id.clone(),
            OAuthClient {
                client_id: v.client_id.clone(),
                name: v.name.clone(),
                redirect_uris: v.redirect_uris.clone(),
                created_at: epoch(),
            },
        );
        Ok(())
    }
    fn get_oauth_client(&self, id: &str) -> Result<OAuthClient, RepoError> {
        self.oauth_clients
            .get(id)
            .cloned()
            .ok_or(RepoError::NotFound)
    }
    fn upsert_oauth_grant(&mut self, v: &NewOAuthGrant) -> Result<OAuthGrant, RepoError> {
        if let Some(id) = self
            .oauth_grants
            .values()
            .find(|g| {
                g.user_id == v.user_id && g.client_id == v.client_id && g.resource == v.resource
            })
            .map(|g| g.id)
        {
            let changed = self
                .oauth_grants
                .get(&id)
                .is_some_and(|grant| grant.scopes != v.scopes || grant.revoked_at.is_some());
            let grant = self.oauth_grants.get_mut(&id).expect("grant exists");
            grant.scopes = v.scopes.clone();
            grant.revoked_at = None;
            let result = grant.clone();
            if changed {
                self.oauth_access_tokens
                    .retain(|_, token| token.grant_id != id);
                for token in self
                    .oauth_refresh_tokens
                    .values_mut()
                    .filter(|t| t.grant_id == id)
                {
                    token.revoked_at = Some(epoch());
                }
            }
            return Ok(result);
        }
        let id = self.next_oauth_grant_id;
        self.next_oauth_grant_id += 1;
        let grant = OAuthGrant {
            id,
            user_id: v.user_id,
            client_id: v.client_id.clone(),
            scopes: v.scopes.clone(),
            resource: v.resource.clone(),
            created_at: epoch(),
            updated_at: epoch(),
            last_used_at: None,
            revoked_at: None,
        };
        self.oauth_grants.insert(id, grant.clone());
        Ok(grant)
    }
    fn get_oauth_grant(&self, id: i32) -> Result<OAuthGrant, RepoError> {
        self.oauth_grants
            .get(&id)
            .cloned()
            .ok_or(RepoError::NotFound)
    }
    fn list_oauth_grants(&self, owner: i32) -> Result<Vec<(OAuthGrant, OAuthClient)>, RepoError> {
        Ok(self
            .oauth_grants
            .values()
            .filter(|g| g.user_id == owner && g.revoked_at.is_none())
            .filter_map(|g| {
                self.oauth_clients
                    .get(&g.client_id)
                    .cloned()
                    .map(|c| (g.clone(), c))
            })
            .collect())
    }
    fn revoke_oauth_grant(
        &mut self,
        id: i32,
        owner: i32,
        now: NaiveDateTime,
    ) -> Result<bool, RepoError> {
        let Some(g) = self.oauth_grants.get_mut(&id) else {
            return Ok(false);
        };
        if g.user_id != owner {
            return Ok(false);
        }
        g.revoked_at = Some(now);
        self.oauth_access_tokens.retain(|_, t| t.grant_id != id);
        for t in self
            .oauth_refresh_tokens
            .values_mut()
            .filter(|t| t.grant_id == id)
        {
            t.revoked_at = Some(now);
        }
        Ok(true)
    }
    fn insert_oauth_code(&mut self, v: &NewOAuthAuthorizationCode) -> Result<(), RepoError> {
        self.oauth_codes.insert(
            v.code_hash.clone(),
            OAuthAuthorizationCode {
                code_hash: v.code_hash.clone(),
                grant_id: v.grant_id,
                client_id: v.client_id.clone(),
                redirect_uri: v.redirect_uri.clone(),
                code_challenge: v.code_challenge.clone(),
                scopes: v.scopes.clone(),
                resource: v.resource.clone(),
                expires_at: v.expires_at,
                used_at: None,
                created_at: epoch(),
            },
        );
        Ok(())
    }
    fn get_oauth_code(&self, hash: &str) -> Result<OAuthAuthorizationCode, RepoError> {
        self.oauth_codes
            .get(hash)
            .cloned()
            .ok_or(RepoError::NotFound)
    }
    fn consume_oauth_code_and_insert_tokens(
        &mut self,
        hash: &str,
        a: &NewOAuthAccessToken,
        r: &NewOAuthRefreshToken,
        now: NaiveDateTime,
    ) -> Result<bool, RepoError> {
        if self.force_err {
            return Err(RepoError::Pool("force_err".into()));
        }
        if self.oauth_access_tokens.contains_key(&a.token_hash)
            || self.oauth_refresh_tokens.contains_key(&r.token_hash)
        {
            return Err(RepoError::BadInput("duplicate OAuth token hash".into()));
        }
        let Some(code) = self.oauth_codes.get_mut(hash) else {
            return Ok(false);
        };
        if code.used_at.is_some() || code.expires_at <= now {
            return Ok(false);
        }
        code.used_at = Some(now);
        self.insert_oauth_token_rows(a, r);
        Ok(true)
    }
    fn get_oauth_access_token(
        &self,
        hash: &str,
    ) -> Result<(OAuthAccessToken, OAuthGrant, User), RepoError> {
        let t = self
            .oauth_access_tokens
            .get(hash)
            .cloned()
            .ok_or(RepoError::NotFound)?;
        let g = self
            .oauth_grants
            .get(&t.grant_id)
            .cloned()
            .ok_or(RepoError::NotFound)?;
        let u = self
            .users
            .get(&g.user_id)
            .cloned()
            .ok_or(RepoError::NotFound)?;
        Ok((t, g, u))
    }
    fn get_oauth_refresh_token(
        &self,
        hash: &str,
    ) -> Result<(OAuthRefreshToken, OAuthGrant), RepoError> {
        let t = self
            .oauth_refresh_tokens
            .get(hash)
            .cloned()
            .ok_or(RepoError::NotFound)?;
        let g = self
            .oauth_grants
            .get(&t.grant_id)
            .cloned()
            .ok_or(RepoError::NotFound)?;
        Ok((t, g))
    }
    fn rotate_oauth_refresh_token(
        &mut self,
        old: &str,
        a: &NewOAuthAccessToken,
        r: &NewOAuthRefreshToken,
        now: NaiveDateTime,
    ) -> Result<bool, RepoError> {
        let Some(t) = self.oauth_refresh_tokens.get_mut(old) else {
            return Ok(false);
        };
        if t.used_at.is_some() || t.revoked_at.is_some() || t.expires_at <= now {
            return Ok(false);
        }
        t.used_at = Some(now);
        t.replaced_by_hash = Some(r.token_hash.clone());
        self.insert_oauth_token_rows(a, r);
        Ok(true)
    }
    fn revoke_oauth_refresh_family(
        &mut self,
        family: &str,
        now: NaiveDateTime,
    ) -> Result<(), RepoError> {
        for t in self
            .oauth_refresh_tokens
            .values_mut()
            .filter(|t| t.family_id == family)
        {
            t.revoked_at = Some(now);
        }
        Ok(())
    }
    fn touch_oauth_access(
        &mut self,
        hash: &str,
        grant_id: i32,
        now: NaiveDateTime,
    ) -> Result<(), RepoError> {
        if let Some(token) = self.oauth_access_tokens.get_mut(hash) {
            token.last_used_at = Some(now);
        }
        if let Some(grant) = self.oauth_grants.get_mut(&grant_id) {
            grant.last_used_at = Some(now);
        }
        Ok(())
    }
}

impl DieselRepoMock {
    fn insert_oauth_token_rows(&mut self, a: &NewOAuthAccessToken, r: &NewOAuthRefreshToken) {
        self.oauth_access_tokens.insert(
            a.token_hash.clone(),
            OAuthAccessToken {
                token_hash: a.token_hash.clone(),
                grant_id: a.grant_id,
                client_id: a.client_id.clone(),
                scopes: a.scopes.clone(),
                resource: a.resource.clone(),
                expires_at: a.expires_at,
                created_at: epoch(),
                last_used_at: None,
            },
        );
        self.oauth_refresh_tokens.insert(
            r.token_hash.clone(),
            OAuthRefreshToken {
                token_hash: r.token_hash.clone(),
                family_id: r.family_id.clone(),
                grant_id: r.grant_id,
                client_id: r.client_id.clone(),
                scopes: r.scopes.clone(),
                resource: r.resource.clone(),
                expires_at: r.expires_at,
                created_at: epoch(),
                used_at: None,
                revoked_at: None,
                replaced_by_hash: None,
            },
        );
    }

    pub fn with_users(users: impl IntoIterator<Item = User>) -> Self {
        let mut map = HashMap::new();
        for u in users {
            map.insert(u.id, u);
        }
        Self {
            users: map,
            statuses: HashMap::new(),
            requirement_statuses: HashMap::new(),
            verification_statuses: HashMap::new(),
            verification_methods: HashMap::new(),
            categories: HashMap::new(),
            applicability: HashMap::new(),
            requirements: HashMap::new(),
            requirement_verification_methods: Vec::new(),
            requirement_versions: HashMap::new(),
            next_version_id: 1,
            verifications: HashMap::new(),
            groups: HashMap::new(),
            group_members: Vec::new(),
            projects: HashMap::new(),
            matrices: Vec::new(),
            project_members: Vec::new(),
            project_reviewers: HashMap::new(),
            logs: Vec::new(),
            force_err: false,
            baselines: Vec::new(),
            baseline_requirements: Vec::new(),
            baseline_traceability: Vec::new(),
            baseline_verifications: Vec::new(),
            next_baseline_id: 1,
            custom_field_definitions: HashMap::new(),
            custom_field_values: Vec::new(),
            next_custom_field_id: 1,
            requirement_comments: Vec::new(),
            discussion_revisions: HashMap::new(),
            next_comment_id: 1,
            requirement_version_links: Vec::new(),
            next_link_id: 1,
            notifications: Vec::new(),
            next_notification_id: 1,
            notification_preferences: Vec::new(),
            next_notification_pref_id: 1,
            workspaces: Vec::new(),
            next_workspace_id: 1,
            email_tokens: Vec::new(),
            next_email_token_id: 1,
            sessions: Vec::new(),
            user_identities: Vec::new(),
            next_user_identity_id: 1,
            saved_views: Vec::new(),
            next_saved_view_id: 1,
            attachments: Vec::new(),
            next_attachment_id: 1,
            baseline_attachments: Vec::new(),
            project_storage_quotas: HashMap::new(),
            verification_controls: HashMap::new(),
            report_templates: Vec::new(),
            next_report_template_id: 1,
            requirement_compliance: HashMap::new(),
            use_cases: Vec::new(),
            use_case_versions: Vec::new(),
            use_case_drafts: Vec::new(),
            use_case_links: Vec::new(),
            use_case_comments: Vec::new(),
            baseline_use_cases: Vec::new(),
            baseline_use_case_links: Vec::new(),
            next_use_case_id: 1,
            oauth_clients: HashMap::new(),
            oauth_grants: HashMap::new(),
            oauth_codes: HashMap::new(),
            oauth_access_tokens: HashMap::new(),
            oauth_refresh_tokens: HashMap::new(),
            next_oauth_grant_id: 1,
            idempotency: HashMap::new(),
            api_tokens: HashMap::new(),
            requirement_workflows: HashMap::new(),
            approval_policies: HashMap::new(),
            version_writers: HashMap::new(),
            next_workflow_transition_id: 1,
        }
    }
    pub fn with_error() -> Self {
        Self {
            users: HashMap::new(),
            statuses: HashMap::new(),
            requirement_statuses: HashMap::new(),
            verification_statuses: HashMap::new(),
            verification_methods: HashMap::new(),
            categories: HashMap::new(),
            applicability: HashMap::new(),
            requirements: HashMap::new(),
            requirement_verification_methods: Vec::new(),
            requirement_versions: HashMap::new(),
            next_version_id: 1,
            verifications: HashMap::new(),
            groups: HashMap::new(),
            group_members: Vec::new(),
            projects: HashMap::new(),
            matrices: Vec::new(),
            project_members: Vec::new(),
            project_reviewers: HashMap::new(),
            logs: Vec::new(),
            force_err: true,
            baselines: Vec::new(),
            baseline_requirements: Vec::new(),
            baseline_traceability: Vec::new(),
            baseline_verifications: Vec::new(),
            next_baseline_id: 1,
            custom_field_definitions: HashMap::new(),
            custom_field_values: Vec::new(),
            next_custom_field_id: 1,
            requirement_comments: Vec::new(),
            discussion_revisions: HashMap::new(),
            next_comment_id: 1,
            requirement_version_links: Vec::new(),
            next_link_id: 1,
            notifications: Vec::new(),
            next_notification_id: 1,
            notification_preferences: Vec::new(),
            next_notification_pref_id: 1,
            workspaces: Vec::new(),
            next_workspace_id: 1,
            email_tokens: Vec::new(),
            next_email_token_id: 1,
            sessions: Vec::new(),
            user_identities: Vec::new(),
            next_user_identity_id: 1,
            saved_views: Vec::new(),
            next_saved_view_id: 1,
            attachments: Vec::new(),
            next_attachment_id: 1,
            baseline_attachments: Vec::new(),
            project_storage_quotas: HashMap::new(),
            verification_controls: HashMap::new(),
            report_templates: Vec::new(),
            next_report_template_id: 1,
            requirement_compliance: HashMap::new(),
            use_cases: Vec::new(),
            use_case_versions: Vec::new(),
            use_case_drafts: Vec::new(),
            use_case_links: Vec::new(),
            use_case_comments: Vec::new(),
            baseline_use_cases: Vec::new(),
            baseline_use_case_links: Vec::new(),
            next_use_case_id: 1,
            oauth_clients: HashMap::new(),
            oauth_grants: HashMap::new(),
            oauth_codes: HashMap::new(),
            oauth_access_tokens: HashMap::new(),
            oauth_refresh_tokens: HashMap::new(),
            next_oauth_grant_id: 1,
            idempotency: HashMap::new(),
            api_tokens: HashMap::new(),
            requirement_workflows: HashMap::new(),
            approval_policies: HashMap::new(),
            version_writers: HashMap::new(),
            next_workflow_transition_id: 1,
        }
    }

    pub fn with_admin_user(mut self) -> Self {
        let mut admin = Self::make_user(1, "admin", "");
        admin.is_admin = true;
        self.users.entry(admin.id).or_insert(admin);
        self
    }

    pub fn with_api_token(
        mut self,
        token_hash: &str,
        user_id: i32,
        project_scope: Option<i32>,
    ) -> Self {
        self.api_tokens
            .insert(token_hash.to_owned(), (user_id, project_scope));
        self
    }

    pub fn make_user(id: i32, username: &str, stored_pw: &str) -> User {
        User {
            id,
            username: username.to_string(),
            name: "name".into(),
            email: "email@example.com".into(),
            creation_date: epoch(),
            last_login: epoch(),
            password_hash: Some(stored_pw.into()),
            is_admin: false,
            email_verified: true,
        }
    }

    pub fn get_conn(&self) -> Result<PooledConnectionWrapper, RepoError> {
        Err(RepoError::Pool(
            "fake repository has no database connection".into(),
        ))
    }
}

impl ApiTokensRepository for DieselRepoMock {
    fn get_user_by_token_hash(&self, token_hash: &str) -> Result<(User, Option<i32>), RepoError> {
        let (user_id, project_scope) = self
            .api_tokens
            .get(token_hash)
            .copied()
            .ok_or(RepoError::NotFound)?;
        let user = self
            .users
            .get(&user_id)
            .cloned()
            .ok_or(RepoError::NotFound)?;
        Ok((user, project_scope))
    }

    fn update_api_token_last_used_at(&mut self, _token_hash: &str) -> Result<(), RepoError> {
        Ok(())
    }
}

impl UserRepository for DieselRepoMock {
    fn get_users_all(&self) -> Result<Vec<User>, RepoError> {
        Ok(self.users.values().cloned().collect())
    }

    fn get_user_by_id(&self, user_id: i32) -> Result<User, RepoError> {
        self.users.get(&user_id).cloned().ok_or(RepoError::NotFound)
    }

    fn get_user_by_username(&self, uname: &str) -> Result<Option<User>, RepoError> {
        if self.force_err {
            return Err(RepoError::Pool("forced test error".into()));
        }
        let lower = uname.to_lowercase();
        Ok(self
            .users
            .values()
            .find(|u| u.username.to_lowercase() == lower)
            .cloned())
    }

    fn update_user_password(&mut self, user_id: i32, new_hash: &str) -> Result<(), RepoError> {
        if self.force_err {
            return Err(RepoError::Db(diesel::result::Error::RollbackTransaction));
        }
        match self.users.get_mut(&user_id) {
            Some(user) => {
                user.password_hash = Some(new_hash.to_string());
                Ok(())
            }
            None => Err(RepoError::NotFound),
        }
    }

    fn update_user_last_login(
        &mut self,
        user_id: i32,
        at: chrono::NaiveDateTime,
    ) -> Result<(), RepoError> {
        let user = self.users.get_mut(&user_id).ok_or(RepoError::NotFound)?;
        user.last_login = at;
        Ok(())
    }

    fn insert_user(&mut self, new: &NewUser) -> Result<i32, RepoError> {
        // Enforce case-insensitive uniqueness
        let lower_username = new.username.to_lowercase();
        let lower_email = new.email.to_lowercase();
        if self
            .users
            .values()
            .any(|u| u.username.to_lowercase() == lower_username)
        {
            return Err(RepoError::Duplicate(TAKEN_NAMESPACE_MESSAGE.into()));
        }
        if self
            .users
            .values()
            .any(|u| u.email.to_lowercase() == lower_email)
        {
            return Err(RepoError::Duplicate("email is already in use".into()));
        }
        let id = new
            .id
            .unwrap_or_else(|| self.users.keys().max().map(|i| i + 1).unwrap_or(1));
        let user = User {
            id,
            username: new.username.clone(),
            name: new.name.clone(),
            email: new.email.clone(),
            creation_date: epoch(),
            last_login: epoch(),
            password_hash: new.password_hash.clone(),
            is_admin: new.is_admin,
            email_verified: new.email_verified.unwrap_or(true),
        };
        self.users.insert(id, user);
        Ok(id)
    }

    fn update_user(&mut self, user_data: &NewUser) -> Result<bool, RepoError> {
        let id = user_data.id.ok_or(RepoError::NotFound)?;
        match self.users.get_mut(&id) {
            Some(user) => {
                user.username = user_data.username.clone();
                user.name = user_data.name.clone();
                user.email = user_data.email.clone();
                user.password_hash = user_data.password_hash.clone();
                user.is_admin = user_data.is_admin;
                if let Some(email_verified) = user_data.email_verified {
                    user.email_verified = email_verified;
                }
                Ok(true)
            }
            None => Err(RepoError::NotFound),
        }
    }

    fn update_user_without_password(&mut self, user_data: &UpdateUser) -> Result<bool, RepoError> {
        let id = user_data.id.ok_or(RepoError::NotFound)?;
        let lower_username = user_data.username.to_lowercase();
        let lower_email = user_data.email.to_lowercase();
        if self
            .users
            .values()
            .any(|u| u.id != id && u.username.to_lowercase() == lower_username)
        {
            return Err(RepoError::Duplicate(TAKEN_NAMESPACE_MESSAGE.into()));
        }
        if self
            .users
            .values()
            .any(|u| u.id != id && u.email.to_lowercase() == lower_email)
        {
            return Err(RepoError::Duplicate("email is already in use".into()));
        }
        match self.users.get_mut(&id) {
            Some(user) => {
                user.username = user_data.username.clone();
                user.name = user_data.name.clone();
                user.email = user_data.email.clone();
                user.is_admin = user_data.is_admin;
                Ok(true)
            }
            None => Err(RepoError::NotFound),
        }
    }

    fn delete_user(&mut self, user_id: i32) -> Result<User, RepoError> {
        let user = self.users.remove(&user_id).ok_or(RepoError::NotFound)?;
        self.project_members.retain(|pm| pm.user_id != user_id);
        self.user_identities
            .retain(|identity| identity.user_id != user_id);
        Ok(user)
    }

    fn get_user_by_email(&self, email: &str) -> Result<Option<User>, RepoError> {
        if self.force_err {
            return Err(RepoError::Pool("forced test error".into()));
        }
        let lower = email.trim().to_lowercase();
        Ok(self
            .users
            .values()
            .find(|u| u.email.to_lowercase() == lower)
            .cloned())
    }

    fn set_user_email_verified(&mut self, user_id: i32, verified: bool) -> Result<(), RepoError> {
        match self.users.get_mut(&user_id) {
            Some(user) => {
                user.email_verified = verified;
                Ok(())
            }
            None => Err(RepoError::NotFound),
        }
    }
}

impl ExternalIdentityRepository for DieselRepoMock {
    fn get_identity(&self, issuer: &str, subject: &str) -> Result<Option<UserIdentity>, RepoError> {
        Ok(self
            .user_identities
            .iter()
            .find(|identity| identity.issuer == issuer && identity.subject == subject)
            .cloned())
    }

    fn get_identities_for_user(&self, user_id: i32) -> Result<Vec<UserIdentity>, RepoError> {
        Ok(self
            .user_identities
            .iter()
            .filter(|identity| identity.user_id == user_id)
            .cloned()
            .collect())
    }

    fn insert_identity(&mut self, new: &NewUserIdentity) -> Result<i32, RepoError> {
        if self
            .user_identities
            .iter()
            .any(|identity| identity.issuer == new.issuer && identity.subject == new.subject)
        {
            return Err(RepoError::Duplicate(
                "external identity is already connected".into(),
            ));
        }
        if !self.users.contains_key(&new.user_id) {
            return Err(RepoError::NotFound);
        }
        let id = self.next_user_identity_id;
        self.next_user_identity_id += 1;
        self.user_identities.push(UserIdentity {
            id,
            user_id: new.user_id,
            provider_key: new.provider_key.clone(),
            issuer: new.issuer.clone(),
            subject: new.subject.clone(),
            created_at: epoch(),
            last_login_at: None,
        });
        Ok(id)
    }

    fn touch_identity_login(
        &mut self,
        id: i32,
        now: chrono::NaiveDateTime,
    ) -> Result<(), RepoError> {
        let identity = self
            .user_identities
            .iter_mut()
            .find(|identity| identity.id == id)
            .ok_or(RepoError::NotFound)?;
        identity.last_login_at = Some(now);
        Ok(())
    }

    fn delete_identity(&mut self, id: i32, user_id: i32) -> Result<bool, RepoError> {
        let before = self.user_identities.len();
        self.user_identities
            .retain(|identity| identity.id != id || identity.user_id != user_id);
        Ok(before != self.user_identities.len())
    }

    fn delete_identity_preserving_login(
        &mut self,
        id: i32,
        user_id: i32,
        auth_config: &crate::auth::AuthConfig,
    ) -> Result<String, RepoError> {
        let user = self.get_user_by_id(user_id)?;
        let identities = self.get_identities_for_user(user_id)?;
        let selected = identities
            .iter()
            .find(|identity| identity.id == id)
            .ok_or(RepoError::NotFound)?;
        let usable_methods =
            auth_config.usable_authentication_methods(user.password_hash.is_some(), &identities);
        if !usable_methods.allows_unlinking(id) {
            return Err(RepoError::BadInput(
                "cannot remove the last authentication method".into(),
            ));
        }
        let provider = selected.provider_key.clone();
        if self.delete_identity(id, user_id)? {
            Ok(provider)
        } else {
            Err(RepoError::NotFound)
        }
    }
}

impl WorkspacesRepository for DieselRepoMock {
    fn insert_workspace(&mut self, new: &NewWorkspace) -> Result<i32, RepoError> {
        if self.workspaces.iter().any(|w| w.slug == new.slug) {
            return Err(RepoError::Duplicate("workspace slug already in use".into()));
        }
        let id = self.next_workspace_id;
        self.next_workspace_id += 1;
        self.workspaces.push(Workspace {
            id,
            slug: new.slug.clone(),
            name: new.name.clone(),
            owner_user_id: new.owner_user_id,
            kind: new.kind.clone(),
            created_at: epoch(),
            updated_at: epoch(),
        });
        Ok(id)
    }

    fn get_workspace_by_id(&self, id: i32) -> Result<Workspace, RepoError> {
        self.workspaces
            .iter()
            .find(|w| w.id == id)
            .cloned()
            .ok_or(RepoError::NotFound)
    }

    fn get_workspace_by_slug(&self, slug: &str) -> Result<Option<Workspace>, RepoError> {
        Ok(self.workspaces.iter().find(|w| w.slug == slug).cloned())
    }

    fn get_personal_workspace_for_user(
        &self,
        user_id: i32,
    ) -> Result<Option<Workspace>, RepoError> {
        Ok(self
            .workspaces
            .iter()
            .find(|w| w.owner_user_id == user_id && w.kind == "personal")
            .cloned())
    }
}

impl EmailTokensRepository for DieselRepoMock {
    fn count_unexpired_email_tokens(
        &self,
        user_id: i32,
        purpose: &str,
        now: chrono::NaiveDateTime,
    ) -> Result<i64, RepoError> {
        let matching = self
            .email_tokens
            .iter()
            .filter(|t| t.user_id == user_id && t.purpose == purpose && t.expires_at > now);
        Ok(matching.count() as i64)
    }

    fn insert_email_token(&mut self, new: &NewEmailToken) -> Result<i32, RepoError> {
        let id = self.next_email_token_id;
        self.next_email_token_id += 1;
        self.email_tokens.push(EmailToken {
            id,
            user_id: new.user_id,
            token_hash: new.token_hash.clone(),
            purpose: new.purpose.clone(),
            expires_at: new.expires_at,
            used_at: None,
            created_at: epoch(),
        });
        Ok(id)
    }

    fn find_email_token_by_hash(&self, token_hash: &str) -> Result<Option<EmailToken>, RepoError> {
        Ok(self
            .email_tokens
            .iter()
            .find(|t| t.token_hash == token_hash)
            .cloned())
    }

    fn mark_email_token_used(&mut self, id: i32) -> Result<(), RepoError> {
        let now = chrono::Utc::now().naive_utc();
        if let Some(t) = self.email_tokens.iter_mut().find(|t| t.id == id) {
            t.used_at = Some(now);
            Ok(())
        } else {
            Err(RepoError::NotFound)
        }
    }

    fn reset_password_with_token(&mut self, id: i32, new_hash: &str) -> Result<(), RepoError> {
        let user_id = self
            .email_tokens
            .iter()
            .find(|t| {
                t.id == id && t.purpose == EmailToken::PURPOSE_RESET_PASSWORD && t.used_at.is_none()
            })
            .map(|t| t.user_id)
            .ok_or(RepoError::NotFound)?;
        super::SessionRepository::change_password_and_end_sessions(self, user_id, new_hash)?;
        let now = chrono::Utc::now().naive_utc();
        for t in &mut self.email_tokens {
            if t.user_id == user_id && t.purpose == EmailToken::PURPOSE_RESET_PASSWORD {
                t.used_at.get_or_insert(now);
            }
        }
        Ok(())
    }
}

impl super::SessionRepository for DieselRepoMock {
    fn create_session(
        &mut self,
        new: &crate::models::entities::NewSession,
    ) -> Result<(), RepoError> {
        let now = chrono::Utc::now().naive_utc();
        self.sessions.push(crate::models::entities::Session {
            token_hash: new.token_hash.clone(),
            user_id: new.user_id,
            created_at: now,
            expires_at: new.expires_at,
            last_seen_at: now,
            user_agent: new.user_agent.clone(),
            ip_addr: new.ip_addr.clone(),
        });
        Ok(())
    }

    fn find_active_session(
        &self,
        token_hash: &str,
        cutoffs: &super::SessionCutoffs,
    ) -> Result<Option<crate::models::entities::Session>, RepoError> {
        if self.force_err {
            return Err(RepoError::Pool("force_err".into()));
        }
        Ok(self
            .sessions
            .iter()
            .find(|s| s.token_hash == token_hash && cutoffs.allows(s))
            .cloned())
    }

    fn touch_session(
        &mut self,
        token_hash: &str,
        now: chrono::NaiveDateTime,
        older_than: chrono::NaiveDateTime,
    ) -> Result<bool, RepoError> {
        if let Some(s) = self
            .sessions
            .iter_mut()
            .find(|s| s.token_hash == token_hash && s.last_seen_at < older_than)
        {
            s.last_seen_at = now;
            return Ok(true);
        }
        Ok(false)
    }

    fn delete_session(&mut self, token_hash: &str) -> Result<(), RepoError> {
        self.sessions.retain(|s| s.token_hash != token_hash);
        Ok(())
    }

    fn delete_user_sessions(&mut self, user_id: i32) -> Result<(), RepoError> {
        self.sessions.retain(|s| s.user_id != user_id);
        Ok(())
    }

    fn change_password_and_end_sessions(
        &mut self,
        user_id: i32,
        new_hash: &str,
    ) -> Result<(), RepoError> {
        self.update_user_password(user_id, new_hash)?;
        self.delete_user_sessions(user_id)
    }

    fn purge_expired_sessions(
        &mut self,
        cutoffs: &super::SessionCutoffs,
    ) -> Result<usize, RepoError> {
        let before = self.sessions.len();
        self.sessions.retain(|s| cutoffs.allows(s));
        Ok(before - self.sessions.len())
    }
}

impl LookupRepository for DieselRepoMock {
    fn get_requirement_status_all(&self) -> Result<Vec<RequirementStatus>, RepoError> {
        Ok(self.requirement_statuses.values().cloned().collect())
    }

    fn get_requirement_status_by_project(
        &self,
        project_id: i32,
    ) -> Result<Vec<RequirementStatus>, RepoError> {
        let mut list: Vec<_> = self
            .requirement_statuses
            .values()
            .filter(|s| s.project_id == project_id)
            .cloned()
            .collect();
        list.sort_by_key(|s| s.id);
        Ok(list)
    }

    fn get_requirement_status_by_id(&self, status_id: i32) -> Result<RequirementStatus, RepoError> {
        self.requirement_statuses
            .get(&status_id)
            .cloned()
            .ok_or(RepoError::NotFound)
    }

    fn get_verification_status_all(&self) -> Result<Vec<VerificationStatus>, RepoError> {
        Ok(self.verification_statuses.values().cloned().collect())
    }

    fn get_verification_status_by_project(
        &self,
        project_id: i32,
    ) -> Result<Vec<VerificationStatus>, RepoError> {
        let mut list: Vec<_> = self
            .verification_statuses
            .values()
            .filter(|s| s.project_id == project_id)
            .cloned()
            .collect();
        list.sort_by_key(|s| s.id);
        Ok(list)
    }

    fn get_verification_status_by_id(
        &self,
        status_id: i32,
    ) -> Result<VerificationStatus, RepoError> {
        self.verification_statuses
            .get(&status_id)
            .cloned()
            .ok_or(RepoError::NotFound)
    }

    fn get_categories_all(&self) -> Result<Vec<Category>, RepoError> {
        Ok(self.categories.values().cloned().collect())
    }

    fn get_category_by_id(&self, category_id: i32) -> Result<Category, RepoError> {
        self.categories
            .get(&category_id)
            .cloned()
            .ok_or(RepoError::NotFound)
    }

    fn get_categories_by_project(&self, project_id: i32) -> Result<Vec<Category>, RepoError> {
        Ok(self
            .categories
            .values()
            .filter(|c| c.project_id == project_id)
            .cloned()
            .collect())
    }

    fn get_applicability_all(&self) -> Result<Vec<Applicability>, RepoError> {
        Ok(self.applicability.values().cloned().collect())
    }

    fn get_applicability_by_id(&self, applicability_id: i32) -> Result<Applicability, RepoError> {
        self.applicability
            .get(&applicability_id)
            .cloned()
            .ok_or(RepoError::NotFound)
    }

    fn get_applicability_by_project(
        &self,
        project_id: i32,
    ) -> Result<Vec<Applicability>, RepoError> {
        Ok(self
            .applicability
            .values()
            .filter(|a| a.project_id == project_id)
            .cloned()
            .collect())
    }

    fn get_verification_methods_all(&self) -> Result<Vec<VerificationMethod>, RepoError> {
        Ok(self.verification_methods.values().cloned().collect())
    }

    fn get_verification_method_by_id(
        &self,
        verification_method_id: i32,
    ) -> Result<VerificationMethod, RepoError> {
        self.verification_methods
            .get(&verification_method_id)
            .cloned()
            .ok_or(RepoError::NotFound)
    }

    fn get_verification_methods_by_project(
        &self,
        project_id: i32,
    ) -> Result<Vec<VerificationMethod>, RepoError> {
        Ok(self
            .verification_methods
            .values()
            .filter(|v| v.project_id == project_id)
            .cloned()
            .collect())
    }

    fn insert_new_verification_method(
        &mut self,
        new: &NewVerificationMethod,
    ) -> Result<i32, RepoError> {
        let id = new.id.unwrap_or_else(|| {
            self.verification_methods
                .keys()
                .max()
                .map(|i| i + 1)
                .unwrap_or(1)
        });
        let verification = VerificationMethod {
            id,
            title: new.title.clone(),
            description: new.description.clone(),
            tag: new.tag.clone(),
            project_id: new.project_id,
        };
        self.verification_methods.insert(id, verification);
        Ok(id)
    }

    fn edit_verification_method(&mut self, new: &NewVerificationMethod) -> Result<bool, RepoError> {
        let id = new.id.ok_or(RepoError::NotFound)?;
        match self.verification_methods.get_mut(&id) {
            Some(v) => {
                v.title = new.title.clone();
                v.description = new.description.clone();
                v.tag = new.tag.clone();
                v.project_id = new.project_id;
                Ok(true)
            }
            None => Err(RepoError::NotFound),
        }
    }

    fn delete_verification_method(
        &mut self,
        verification_method_id: i32,
    ) -> Result<VerificationMethod, RepoError> {
        let verification = self
            .verification_methods
            .remove(&verification_method_id)
            .ok_or(RepoError::NotFound)?;
        self.requirement_verification_methods
            .retain(|(_, vid)| *vid != verification_method_id);
        Ok(verification)
    }

    fn insert_new_category(&mut self, _new: &NewCategory) -> Result<i32, RepoError> {
        let id = _new
            .id
            .unwrap_or_else(|| self.categories.keys().max().map(|i| i + 1).unwrap_or(1));
        let cat = Category {
            id,
            title: _new.title.clone(),
            description: _new.description.clone(),
            tag: _new.tag.clone(),
            project_id: _new.project_id,
        };
        self.categories.insert(id, cat);
        Ok(id)
    }
    fn edit_category(&mut self, _new: &NewCategory) -> Result<bool, RepoError> {
        let id = _new.id.ok_or(RepoError::NotFound)?;
        match self.categories.get_mut(&id) {
            Some(cat) => {
                cat.title = _new.title.clone();
                cat.description = _new.description.clone();
                cat.tag = _new.tag.clone();
                cat.project_id = _new.project_id;
                Ok(true)
            }
            None => Err(RepoError::NotFound),
        }
    }
    fn delete_category(&mut self, category_id: i32) -> Result<Category, RepoError> {
        self.categories
            .remove(&category_id)
            .ok_or(RepoError::NotFound)
    }
    fn insert_new_applicability(&mut self, _new: &NewApplicability) -> Result<i32, RepoError> {
        let id = _new
            .id
            .unwrap_or_else(|| self.applicability.keys().max().map(|i| i + 1).unwrap_or(1));
        let app = Applicability {
            id,
            title: _new.title.clone(),
            description: _new.description.clone(),
            tag: _new.tag.clone(),
            project_id: _new.project_id,
        };
        self.applicability.insert(id, app);
        Ok(id)
    }
    fn edit_applicability(&mut self, _new: &NewApplicability) -> Result<bool, RepoError> {
        let id = _new.id.ok_or(RepoError::NotFound)?;
        match self.applicability.get_mut(&id) {
            Some(app) => {
                app.title = _new.title.clone();
                app.description = _new.description.clone();
                app.tag = _new.tag.clone();
                app.project_id = _new.project_id;
                Ok(true)
            }
            None => Err(RepoError::NotFound),
        }
    }
    fn delete_applicability(&mut self, applicability_id: i32) -> Result<Applicability, RepoError> {
        self.applicability
            .remove(&applicability_id)
            .ok_or(RepoError::NotFound)
    }

    fn create_requirement_status(&mut self, new: &NewRequirementStatus) -> Result<i32, RepoError> {
        let id = new.id.unwrap_or_else(|| {
            self.requirement_statuses
                .keys()
                .max()
                .map(|i| i + 1)
                .unwrap_or(1)
        });
        let status = RequirementStatus {
            id,
            title: new.title.clone(),
            description: new.description.clone(),
            tag: new.tag.clone(),
            project_id: new.project_id,
            is_system: new.is_system,
            tag_color: new.tag_color.clone(),
        };
        self.requirement_statuses.insert(id, status.clone());
        self.statuses.insert(id, status); // Keep backward compat with legacy field
        Ok(id)
    }

    fn create_verification_status(
        &mut self,
        new: &NewVerificationStatus,
    ) -> Result<i32, RepoError> {
        let id = new.id.unwrap_or_else(|| {
            self.verification_statuses
                .keys()
                .max()
                .map(|i| i + 1)
                .unwrap_or(1)
        });
        let status = VerificationStatus {
            id,
            title: new.title.clone(),
            description: new.description.clone(),
            tag: new.tag.clone(),
            project_id: new.project_id,
            is_system: new.is_system,
            tag_color: new.tag_color.clone(),
            outcome: crate::repository::diesel_repo::lookups::resolved_outcome(new),
        };
        self.verification_statuses.insert(id, status);
        Ok(id)
    }

    fn update_requirement_status(
        &mut self,
        id: i32,
        payload: &NewRequirementStatus,
    ) -> Result<bool, RepoError> {
        let status = self
            .requirement_statuses
            .get_mut(&id)
            .ok_or(RepoError::NotFound)?;
        if status.is_system {
            return Err(RepoError::BadInput("Cannot modify system status".into()));
        }
        status.title = payload.title.clone();
        status.description = payload.description.clone();
        status.tag = payload.tag.clone();
        status.tag_color = payload.tag_color.clone();
        if let Some(ref mut s) = self.statuses.get_mut(&id) {
            s.title = payload.title.clone();
            s.description = payload.description.clone();
            s.tag = payload.tag.clone();
            s.tag_color = payload.tag_color.clone();
        }
        Ok(true)
    }

    fn delete_requirement_status(&mut self, id: i32) -> Result<RequirementStatus, RepoError> {
        let status = self
            .requirement_statuses
            .get(&id)
            .cloned()
            .ok_or(RepoError::NotFound)?;
        if status.is_system {
            return Err(RepoError::BadInput("Cannot delete system status".into()));
        }
        let in_use = self
            .requirement_versions
            .values()
            .any(|v| v.status_id == id);
        if in_use {
            return Err(RepoError::BadInput(
                "Cannot delete status: it is in use by requirement versions".into(),
            ));
        }
        self.requirement_statuses.remove(&id);
        self.statuses.remove(&id);
        Ok(status)
    }

    fn update_verification_status(
        &mut self,
        id: i32,
        payload: &NewVerificationStatus,
    ) -> Result<bool, RepoError> {
        let status = self
            .verification_statuses
            .get_mut(&id)
            .ok_or(RepoError::NotFound)?;
        if status.is_system {
            return Err(RepoError::BadInput("Cannot modify system status".into()));
        }
        status.title = payload.title.clone();
        status.description = payload.description.clone();
        status.tag = payload.tag.clone();
        status.tag_color = payload.tag_color.clone();
        if let Some(outcome) = &payload.outcome {
            status.outcome = outcome.clone();
        }
        Ok(true)
    }

    fn delete_verification_status(&mut self, id: i32) -> Result<VerificationStatus, RepoError> {
        let status = self
            .verification_statuses
            .get(&id)
            .cloned()
            .ok_or(RepoError::NotFound)?;
        if status.is_system {
            return Err(RepoError::BadInput("Cannot delete system status".into()));
        }
        let in_use = self.verifications.values().any(|v| v.status_id == id);
        if in_use {
            return Err(RepoError::BadInput(
                "Cannot delete status: it is in use by verifications".into(),
            ));
        }
        self.verification_statuses
            .remove(&id)
            .ok_or(RepoError::NotFound)
    }
}

impl RequirementsRepository for DieselRepoMock {
    fn get_requirement_by_id(&self, requirement_id: i32) -> Result<Requirement, RepoError> {
        self.requirements
            .get(&requirement_id)
            .cloned()
            .ok_or(RepoError::NotFound)
    }

    fn get_requirements_all(&self) -> Result<Vec<Requirement>, RepoError> {
        Ok(self.requirements.values().cloned().collect())
    }

    fn get_requirements_by_project(&self, project_id: i32) -> Result<Vec<Requirement>, RepoError> {
        Ok(self
            .requirements
            .values()
            .filter(|r| r.project_id == project_id)
            .cloned()
            .collect())
    }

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
    ) -> Result<Vec<Requirement>, RepoError> {
        let verification_ids = verification_filter
            .map(|vid| {
                self.get_requirement_ids_by_verification_method(vid)
                    .unwrap_or_default()
            })
            .unwrap_or_default();
        let mut reqs: Vec<Requirement> = self
            .requirements
            .values()
            .filter(|r| {
                r.project_id == project_id
                    && status_filter.is_none_or(|s| r.status_id == s)
                    && verification_filter.is_none_or(|_| verification_ids.contains(&r.id))
                    && category_filter.is_none_or(|c| r.category_id == c)
                    && applicability_filter.is_none_or(|a| r.applicability_id == a)
                    && custom_field_filters.is_none_or(|filters| {
                        r.current_version_id.is_some_and(|vid| {
                            filters.iter().all(|(field_id, value)| {
                                self.custom_field_values.iter().any(|(v, fid, val)| {
                                    *v == vid
                                        && *fid == *field_id
                                        && val.as_deref().unwrap_or("") == value.as_str()
                                })
                            })
                        })
                    })
            })
            .cloned()
            .collect();
        reqs.sort_by(|a, b| {
            match (
                a.reference_code.trim().is_empty(),
                b.reference_code.trim().is_empty(),
            ) {
                (false, false) => a.reference_code.cmp(&b.reference_code),
                (false, true) => std::cmp::Ordering::Less,
                (true, false) => std::cmp::Ordering::Greater,
                (true, true) => a.id.cmp(&b.id),
            }
        });
        let offset = offset as usize;
        let limit = limit as usize;
        Ok(reqs.into_iter().skip(offset).take(limit).collect())
    }

    fn get_verification_method_ids_for_requirement(
        &self,
        requirement_id: i32,
    ) -> Result<Vec<i32>, RepoError> {
        let mut ids: Vec<i32> = self
            .requirement_verification_methods
            .iter()
            .filter(|(req_id, _)| *req_id == requirement_id)
            .map(|(_, ver_id)| *ver_id)
            .collect();
        ids.sort_unstable();
        Ok(ids)
    }

    fn get_verification_method_ids_for_version(
        &self,
        version_id: i32,
    ) -> Result<Vec<i32>, RepoError> {
        let version = self
            .requirement_versions
            .get(&version_id)
            .ok_or(RepoError::NotFound)?;
        let requirement_id = version.requirement_id;
        let is_current = self
            .requirements
            .get(&requirement_id)
            .map(|r| r.current_version_id == Some(version_id))
            .unwrap_or(false);
        if !is_current {
            return Ok(vec![]);
        }
        let mut ids: Vec<i32> = self
            .requirement_verification_methods
            .iter()
            .filter(|(req_id, _)| *req_id == requirement_id)
            .map(|(_, ver_id)| *ver_id)
            .collect();
        ids.sort_unstable();
        Ok(ids)
    }

    fn get_requirement_ids_by_verification_method(
        &self,
        verification_method_id: i32,
    ) -> Result<Vec<i32>, RepoError> {
        Ok(self
            .requirement_verification_methods
            .iter()
            .filter(|(_, ver_id)| *ver_id == verification_method_id)
            .map(|(req_id, _)| *req_id)
            .collect())
    }

    fn set_requirement_verification_methods(
        &mut self,
        requirement_id: i32,
        verification_method_ids: &[i32],
    ) -> Result<(), RepoError> {
        // Mirror the DB trigger: verification methods must belong to the same project
        // as the requirement.
        if let Some(req) = self.requirements.get(&requirement_id) {
            let req_project = req.project_id;
            for &ver_id in verification_method_ids {
                if ver_id <= 0 {
                    continue;
                }
                if let Some(vm) = self.verification_methods.get(&ver_id)
                    && vm.project_id != req_project
                {
                    return Err(RepoError::CrossProjectViolation(format!(
                        "requirement {} (project {}) cannot use verification method {} from project {}",
                        requirement_id, req_project, ver_id, vm.project_id
                    )));
                }
            }
        }
        self.requirement_verification_methods
            .retain(|(req_id, _)| *req_id != requirement_id);
        for &ver_id in verification_method_ids {
            if ver_id > 0 {
                self.requirement_verification_methods
                    .push((requirement_id, ver_id));
            }
        }
        Ok(())
    }

    fn insert_new_requirement(&mut self, _new: &NewRequirement) -> Result<i32, RepoError> {
        let id = _new
            .id
            .unwrap_or_else(|| self.requirements.keys().max().map(|i| i + 1).unwrap_or(1));
        let now = epoch();
        let version_id = self.next_version_id;
        self.next_version_id += 1;
        let created_at = version_created_at(version_id);
        let version = RequirementVersion {
            id: version_id,
            requirement_id: id,
            title: _new.title.clone(),
            description: _new.description.clone(),
            status_id: _new.status_id,
            author_id: _new.author_id,
            reviewer_id: _new.reviewer_id,
            category_id: _new.category_id,
            applicability_id: _new.applicability_id,
            justification: _new.justification.clone(),
            deadline_date: Some(now),
            created_at,
            approval_state: "draft".to_string(),
            approved_by: None,
            approved_at: None,
            reviewed_by: None,
            reviewed_at: None,
        };
        self.requirement_versions.insert(version_id, version);
        let req = Requirement {
            id,
            current_version_id: Some(version_id),
            same_as_current: None,
            title: _new.title.clone(),
            description: _new.description.clone(),
            status_id: _new.status_id,
            author_id: _new.author_id,
            reviewer_id: _new.reviewer_id,
            reference_code: _new.reference_code.clone(),
            category_id: _new.category_id,
            parent_id: None,
            creation_date: now,
            update_date: now,
            deadline_date: Some(now),
            applicability_id: _new.applicability_id,
            justification: _new.justification.clone(),
            project_id: _new.project_id,
            approval_state: "draft".to_string(),
            approved_by: None,
            approved_at: None,
            custom_fields: None,
        };
        self.requirements.insert(id, req);
        Ok(id)
    }

    fn create_requirement_atomic(
        &mut self,
        new: &NewRequirement,
        verification_method_ids: &[i32],
        custom_fields: Option<&[CustomFieldValueInput]>,
        parent_links: &[NewRequirementVersionLink],
        actor_id: i32,
        _mcp_idempotency_identity: Option<&str>,
    ) -> Result<i32, RepoError> {
        let requirements = self.requirements.clone();
        let requirement_versions = self.requirement_versions.clone();
        let requirement_verification_methods = self.requirement_verification_methods.clone();
        let custom_field_values = self.custom_field_values.clone();
        let requirement_version_links = self.requirement_version_links.clone();
        let next_version_id = self.next_version_id;
        let next_link_id = self.next_link_id;

        let result = (|| {
            let id = self.insert_new_requirement(new)?;
            self.set_requirement_verification_methods(id, verification_method_ids)?;
            if let Some(values) = custom_fields
                && let Some(version_id) = self
                    .requirements
                    .get(&id)
                    .and_then(|req| req.current_version_id)
            {
                let values: Vec<(i32, Option<String>)> = values
                    .iter()
                    .map(|v| (v.field_id, v.value.clone()))
                    .collect();
                self.set_custom_field_values_for_version(version_id, &values)?;
            }
            let source_version_id = self
                .requirements
                .get(&id)
                .and_then(|req| req.current_version_id)
                .ok_or(RepoError::NotFound)?;
            self.version_writers.insert(source_version_id, actor_id);
            for link in parent_links {
                let mut new_link = link.clone();
                new_link.source_version_id = source_version_id;
                self.insert_requirement_version_link(&new_link)?;
            }
            Ok(id)
        })();

        if result.is_err() {
            self.requirements = requirements;
            self.requirement_versions = requirement_versions;
            self.requirement_verification_methods = requirement_verification_methods;
            self.custom_field_values = custom_field_values;
            self.requirement_version_links = requirement_version_links;
            self.next_version_id = next_version_id;
            self.next_link_id = next_link_id;
        }
        result
    }

    fn edit_requirement(&mut self, _new: &NewRequirement) -> Result<bool, RepoError> {
        let id = _new.id.ok_or(RepoError::NotFound)?;
        match self.requirements.get_mut(&id) {
            Some(req) => {
                let old_version_id = req.current_version_id;
                let now = epoch();
                let version_id = self.next_version_id;
                self.next_version_id += 1;
                let created_at = version_created_at(version_id);
                let version = RequirementVersion {
                    id: version_id,
                    requirement_id: id,
                    title: _new.title.clone(),
                    description: _new.description.clone(),
                    status_id: _new.status_id,
                    author_id: _new.author_id,
                    reviewer_id: _new.reviewer_id,
                    category_id: _new.category_id,
                    applicability_id: _new.applicability_id,
                    justification: _new.justification.clone(),
                    deadline_date: Some(now),
                    created_at,
                    approval_state: "draft".to_string(),
                    approved_by: None,
                    approved_at: None,
                    reviewed_by: None,
                    reviewed_at: None,
                };
                self.requirement_versions.insert(version_id, version);
                if let Some(old_vid) = old_version_id {
                    for link in &mut self.requirement_version_links {
                        if link.source_version_id == old_vid {
                            link.source_version_id = version_id;
                        }
                        if link.target_version_id == old_vid {
                            link.target_version_id = version_id;
                        }
                    }
                }
                req.current_version_id = Some(version_id);
                req.title = _new.title.clone();
                req.description = _new.description.clone();
                req.status_id = _new.status_id;
                req.author_id = _new.author_id;
                req.reviewer_id = _new.reviewer_id;
                req.reference_code = _new.reference_code.clone();
                req.category_id = _new.category_id;
                req.applicability_id = _new.applicability_id;
                req.justification = _new.justification.clone();
                req.project_id = _new.project_id;
                req.update_date = now;
                req.approval_state = "draft".to_string();
                req.approved_by = None;
                req.approved_at = None;
                Ok(true)
            }
            None => Err(RepoError::NotFound),
        }
    }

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
    ) -> Result<Requirement, RepoError> {
        let requirements = self.requirements.clone();
        let requirement_versions = self.requirement_versions.clone();
        let requirement_verification_methods = self.requirement_verification_methods.clone();
        let custom_field_values = self.custom_field_values.clone();
        let requirement_version_links = self.requirement_version_links.clone();
        let matrices = self.matrices.clone();
        let next_version_id = self.next_version_id;
        let next_link_id = self.next_link_id;

        let result = (|| {
            let current = self.get_requirement_by_id(requirement_id)?;
            let old_version_id = current.current_version_id;
            if current.project_id != new.project_id {
                return Err(RepoError::CrossProjectViolation(
                    "requirement project cannot be changed".into(),
                ));
            }
            if let Some(guard) = guard {
                guard.check(old_version_id, &current.approval_state)?;
            }
            let same_content = custom_fields.is_none()
                && old_version_id
                    .and_then(|id| self.requirement_versions.get(&id))
                    .is_some_and(|old| new.has_content_of(old))
                && self.get_verification_method_ids_for_requirement(requirement_id)?
                    == verification_method_ids;
            let writer = if same_content {
                old_version_id.and_then(|id| self.version_writers.get(&id).copied())
            } else {
                Some(actor_id)
            };
            let updated = self.edit_requirement(new)?;
            if !updated {
                return Err(RepoError::NotFound);
            }
            self.set_requirement_verification_methods(requirement_id, verification_method_ids)?;
            let requirement = self.get_requirement_by_id(requirement_id)?;
            if let (Some(approval), Some(version_id)) = (
                guard.and_then(|g| g.new_version_approval.as_ref()),
                requirement.current_version_id,
            ) {
                if let Some(version) = self.requirement_versions.get_mut(&version_id) {
                    version.approval_state = approval.state.clone();
                    version.approved_by = approval.approved_by;
                    version.approved_at = approval.approved_at;
                    version.reviewed_by = approval.reviewed_by;
                    version.reviewed_at = approval.reviewed_at;
                }
                if let Some(req) = self.requirements.get_mut(&requirement_id) {
                    req.approval_state = approval.state.clone();
                    req.approved_by = approval.approved_by;
                    req.approved_at = approval.approved_at;
                }
            }
            if let (Some(version_id), Some(writer)) = (requirement.current_version_id, writer) {
                self.version_writers.insert(version_id, writer);
            }
            if let Some(version_id) = requirement.current_version_id {
                // Without custom fields in the update, keep the previous version's (issue #369).
                let values: Vec<(i32, Option<String>)> = match custom_fields {
                    Some(values) => values
                        .iter()
                        .map(|v| (v.field_id, v.value.clone()))
                        .collect(),
                    None => self
                        .custom_field_values
                        .iter()
                        .filter(|(vid, _, _)| Some(*vid) == old_version_id)
                        .map(|(_, field_id, value)| (*field_id, value.clone()))
                        .collect(),
                };
                if custom_fields.is_some() || !values.is_empty() {
                    self.set_custom_field_values_for_version(version_id, &values)?;
                }
            }
            let requirement = self.get_requirement_by_id(requirement_id)?;
            self.mark_links_suspect_for_requirement(
                requirement_id,
                suspect_reason,
                requirement.current_version_id,
                Some(actor_id),
            )?;
            if let Some(links) = parent_links
                && let Some(source_version_id) = requirement.current_version_id
            {
                self.delete_requirement_version_links_by_source_version(source_version_id)?;
                for link in links {
                    let mut new_link = link.clone();
                    new_link.source_version_id = source_version_id;
                    self.insert_requirement_version_link(&new_link)?;
                }
            }
            self.get_requirement_by_id(requirement_id)
        })();

        if result.is_err() {
            self.requirements = requirements;
            self.requirement_versions = requirement_versions;
            self.requirement_verification_methods = requirement_verification_methods;
            self.custom_field_values = custom_field_values;
            self.requirement_version_links = requirement_version_links;
            self.matrices = matrices;
            self.next_version_id = next_version_id;
            self.next_link_id = next_link_id;
        }
        result
    }

    fn delete_requirement(&mut self, requirement_id: i32) -> Result<Requirement, RepoError> {
        self.requirements
            .remove(&requirement_id)
            .ok_or(RepoError::NotFound)
    }

    fn update_requirement(&mut self, _req: i32) -> Result<(), RepoError> {
        match self.requirements.get_mut(&_req) {
            Some(req) => {
                req.update_date = epoch();
                Ok(())
            }
            None => Err(RepoError::NotFound),
        }
    }

    fn list_requirement_versions(
        &self,
        requirement_id: i32,
    ) -> Result<Vec<RequirementVersion>, RepoError> {
        let mut versions: Vec<RequirementVersion> = self
            .requirement_versions
            .values()
            .filter(|v| v.requirement_id == requirement_id)
            .cloned()
            .collect();
        versions.sort_by_key(|b| std::cmp::Reverse(b.created_at));
        Ok(versions)
    }

    fn get_requirement_version_by_id(
        &self,
        version_id: i32,
    ) -> Result<RequirementVersion, RepoError> {
        self.requirement_versions
            .get(&version_id)
            .cloned()
            .ok_or(RepoError::NotFound)
    }

    fn set_requirement_version_approval(
        &mut self,
        version_id: i32,
        new_state: &str,
        approved_by_user_id: i32,
    ) -> Result<RequirementVersion, RepoError> {
        use crate::status_enums::ApprovalState;
        let mut version = self
            .requirement_versions
            .get(&version_id)
            .cloned()
            .ok_or(RepoError::NotFound)?;
        let current = ApprovalState::from_db_string(&version.approval_state).ok_or_else(|| {
            RepoError::BadInput(format!(
                "invalid approval_state: {}",
                version.approval_state
            ))
        })?;
        let target = ApprovalState::from_db_string(new_state)
            .ok_or_else(|| RepoError::BadInput(format!("invalid approval_state: {}", new_state)))?;
        if !current.can_transition_to(target) {
            return Err(RepoError::BadInput(format!(
                "invalid transition: {} -> {}",
                version.approval_state, new_state
            )));
        }
        if current == target {
            return Ok(version);
        }
        version.approval_state = target.to_db_string().to_string();
        if target == ApprovalState::Reviewed {
            version.reviewed_by = Some(approved_by_user_id);
            version.reviewed_at = Some(epoch());
        }
        if target == ApprovalState::Approved {
            version.approved_by = Some(approved_by_user_id);
            version.approved_at = Some(epoch());
        }
        self.requirement_versions
            .insert(version_id, version.clone());
        if let Some(req) = self.requirements.get_mut(&version.requirement_id)
            && req.current_version_id == Some(version_id)
        {
            req.approval_state = version.approval_state.clone();
            req.approved_by = version.approved_by;
            req.approved_at = version.approved_at;
        }
        let _ = self.mark_links_suspect_for_requirement(
            version.requirement_id,
            "Approval state changed",
            Some(version_id),
            Some(approved_by_user_id),
        )?;
        Ok(version)
    }
}

impl VerificationsRepository for DieselRepoMock {
    fn get_verification_by_id(&self, verification_id: i32) -> Result<Verification, RepoError> {
        self.verifications
            .get(&verification_id)
            .cloned()
            .ok_or(RepoError::NotFound)
    }

    fn get_verifications_all(&self) -> Result<Vec<Verification>, RepoError> {
        Ok(self.verifications.values().cloned().collect())
    }

    fn get_verifications_by_project(
        &self,
        project_id: i32,
    ) -> Result<Vec<Verification>, RepoError> {
        Ok(self
            .verifications
            .values()
            .filter(|v| v.project_id == project_id)
            .cloned()
            .collect())
    }

    fn get_requirements_for_verification(
        &self,
        verification_id: i32,
    ) -> Result<Vec<Requirement>, RepoError> {
        let ids: Vec<i32> = self
            .matrices
            .iter()
            .filter(|m| m.verification_id == verification_id)
            .map(|m| m.req_id)
            .collect();
        Ok(ids
            .into_iter()
            .filter_map(|id| self.requirements.get(&id).cloned())
            .collect())
    }

    fn get_verifications_for_requirement(
        &self,
        requirement_id: i32,
    ) -> Result<Vec<Verification>, RepoError> {
        let ids: Vec<i32> = self
            .matrices
            .iter()
            .filter(|m| m.req_id == requirement_id)
            .map(|m| m.verification_id)
            .collect();
        Ok(ids
            .into_iter()
            .filter_map(|id| self.verifications.get(&id).cloned())
            .collect())
    }

    fn get_impacted_verifications_for_requirement(
        &self,
        requirement_id: i32,
    ) -> Result<Vec<Verification>, RepoError> {
        let ids: Vec<i32> = self
            .matrices
            .iter()
            .filter(|m| m.req_id == requirement_id && m.suspect)
            .map(|m| m.verification_id)
            .collect();
        Ok(ids
            .into_iter()
            .filter_map(|id| self.verifications.get(&id).cloned())
            .collect())
    }

    fn insert_verification(&mut self, _new: &NewVerification) -> Result<i32, RepoError> {
        let id = _new
            .id
            .unwrap_or_else(|| self.verifications.keys().max().map(|i| i + 1).unwrap_or(1));
        let verification = Verification {
            id,
            name: _new.name.clone(),
            description: _new.description.clone(),
            source: _new.source.clone(),
            status_id: _new.status_id,
            reference_code: _new.reference_code.clone(),
            parent_id: _new.parent_id,
            project_id: _new.project_id,
            verification_method_id: _new.verification_method_id,
            author_id: _new.author_id,
            reviewer_id: _new.reviewer_id,
            status_set_by: None,
            status_set_at: None,
        };
        self.verifications.insert(id, verification);
        Ok(id)
    }

    fn insert_verification_idempotent(
        &mut self,
        new: &NewVerification,
        _mcp_idempotency_identity: Option<&str>,
    ) -> Result<i32, RepoError> {
        self.insert_verification(new)
    }

    fn edit_verification(&mut self, _new: &NewVerification) -> Result<bool, RepoError> {
        let id = _new.id.ok_or(RepoError::NotFound)?;
        match self.verifications.get_mut(&id) {
            Some(verification) => {
                verification.name = _new.name.clone();
                verification.description = _new.description.clone();
                verification.source = _new.source.clone();
                verification.status_id = _new.status_id;
                verification.parent_id = _new.parent_id;
                verification.project_id = _new.project_id;
                verification.verification_method_id = _new.verification_method_id;
                verification.author_id = _new.author_id;
                verification.reviewer_id = _new.reviewer_id;
                Ok(true)
            }
            None => Err(RepoError::NotFound),
        }
    }

    fn save_verification(
        &mut self,
        change: &crate::repository::VerificationChange<'_>,
    ) -> Result<(), RepoError> {
        let current = self.get_verification_by_id(change.id)?;
        let linked = self
            .matrices
            .iter()
            .filter(|m| m.verification_id == change.id);
        change.check(&current, linked.map(|m| m.req_id))?;
        let mut new = change.new.clone();
        new.id = Some(change.id);
        self.edit_verification(&new)?;
        if let Some(verification) = self.verifications.get_mut(&change.id) {
            verification.reference_code = new.reference_code;
        }
        if current.status_id != new.status_id {
            self.record_verification_status_audit(change.id, change.actor_id)?;
        }
        if let Some(ids) = change.requirement_ids {
            self.update_verification_requirement_links(change.id, ids)?;
        }
        Ok(())
    }

    fn delete_verification(&mut self, verification_id: i32) -> Result<Verification, RepoError> {
        self.verifications
            .remove(&verification_id)
            .ok_or(RepoError::NotFound)
    }

    fn update_verification_requirement_links(
        &mut self,
        _verification_id: i32,
        _requirement_ids: &[i32],
    ) -> Result<(), RepoError> {
        self.matrices
            .retain(|m| m.verification_id != _verification_id);
        let project_id = self
            .verifications
            .get(&_verification_id)
            .map(|v| v.project_id)
            .unwrap_or(0);
        for &id in _requirement_ids {
            if let Some(req) = self.requirements.get(&id)
                && req.project_id != project_id
            {
                return Err(RepoError::CrossProjectViolation(format!(
                    "requirement {} belongs to project {} but verification {} is in project {}",
                    id, req.project_id, _verification_id, project_id
                )));
            }
            self.matrices.push(MatrixLink {
                req_id: id,
                verification_id: _verification_id,
                creation_date: epoch(),
                project_id,
                suspect: false,
                suspect_at: None,
                suspect_reason: None,
                cleared_by: None,
                cleared_at: None,
                triggering_version_id: None,
                triggering_user_id: None,
            });
        }
        Ok(())
    }

    fn record_verification_status_audit(
        &mut self,
        verification_id: i32,
        actor_id: i32,
    ) -> Result<(), RepoError> {
        if let Some(v) = self.verifications.get_mut(&verification_id) {
            v.status_set_by = Some(actor_id);
            v.status_set_at = Some(epoch());
        }
        Ok(())
    }
}

impl GroupsRepository for DieselRepoMock {
    fn get_groups_all(&self) -> Result<Vec<Group>, RepoError> {
        Ok(self.groups.values().cloned().collect())
    }

    fn get_group_by_id(&self, group_id: i32) -> Result<Group, RepoError> {
        self.groups
            .get(&group_id)
            .cloned()
            .ok_or(RepoError::NotFound)
    }

    fn get_group_by_slug(&self, slug: &str) -> Result<Group, RepoError> {
        self.groups
            .values()
            .find(|g| g.slug == slug)
            .cloned()
            .ok_or(RepoError::NotFound)
    }

    fn insert_new_group(&mut self, new: &NewGroupRow) -> Result<i32, RepoError> {
        if self.groups.values().any(|group| group.slug == new.slug) {
            return Err(RepoError::Duplicate(TAKEN_NAMESPACE_MESSAGE.into()));
        }
        let id = self.groups.keys().max().map(|i| i + 1).unwrap_or(1);
        let now = epoch();
        let group = Group {
            id,
            name: new.name.clone(),
            slug: new.slug.clone(),
            description: new.description.clone(),
            owner_id: new.owner_id,
            created_at: now,
            updated_at: now,
        };
        self.groups.insert(id, group);
        Ok(id)
    }

    fn edit_group(&mut self, group_id: i32, update: &UpdateGroup) -> Result<bool, RepoError> {
        match self.groups.get_mut(&group_id) {
            Some(group) => {
                group.name = update.name.clone();
                group.description = update.description.clone();
                group.owner_id = update.owner_id;
                group.updated_at = epoch();
                Ok(true)
            }
            None => Err(RepoError::NotFound),
        }
    }

    fn delete_group(&mut self, group_id: i32) -> Result<Group, RepoError> {
        self.groups.remove(&group_id).ok_or(RepoError::NotFound)
    }

    fn get_projects_by_group(&self, group_id: i32) -> Result<Vec<Project>, RepoError> {
        Ok(self
            .projects
            .values()
            .filter(|p| p.group_id == Some(group_id))
            .cloned()
            .collect())
    }
}

impl GroupMembersRepository for DieselRepoMock {
    fn get_members_by_group(&self, group_id: i32) -> Result<Vec<GroupMember>, RepoError> {
        Ok(self
            .group_members
            .iter()
            .filter(|m| m.group_id == group_id)
            .cloned()
            .collect())
    }

    fn get_groups_for_user(&self, user_id: i32) -> Result<Vec<GroupMember>, RepoError> {
        Ok(self
            .group_members
            .iter()
            .filter(|m| m.user_id == user_id)
            .cloned()
            .collect())
    }

    fn add_group_member(&mut self, new: &NewGroupMember) -> Result<(), RepoError> {
        self.group_members
            .retain(|m| !(m.group_id == new.group_id && m.user_id == new.user_id));
        self.group_members.push(GroupMember {
            group_id: new.group_id,
            user_id: new.user_id,
            role: new.role,
            created_at: epoch(),
            updated_at: epoch(),
        });
        Ok(())
    }

    fn update_group_member_role(
        &mut self,
        group_id: i32,
        user_id: i32,
        role: i32,
    ) -> Result<(), RepoError> {
        if let Some(m) = self
            .group_members
            .iter_mut()
            .find(|m| m.group_id == group_id && m.user_id == user_id)
        {
            m.role = role;
            m.updated_at = epoch();
            Ok(())
        } else {
            Err(RepoError::NotFound)
        }
    }

    fn remove_group_member(&mut self, group_id: i32, user_id: i32) -> Result<(), RepoError> {
        let before = self.group_members.len();
        self.group_members
            .retain(|m| !(m.group_id == group_id && m.user_id == user_id));
        if self.group_members.len() == before {
            Err(RepoError::NotFound)
        } else {
            Ok(())
        }
    }
}

impl ProjectsRepository for DieselRepoMock {
    fn get_projects_all(&self) -> Result<Vec<Project>, RepoError> {
        Ok(self.projects.values().cloned().collect())
    }

    fn get_project_by_id(&self, _id: i32) -> Result<Project, RepoError> {
        self.projects.get(&_id).cloned().ok_or(RepoError::NotFound)
    }

    fn get_project_by_slug(&self, slug: &str) -> Result<Project, RepoError> {
        let matches: Vec<Project> = self
            .projects
            .values()
            .filter(|project| project.slug == slug)
            .cloned()
            .collect();

        match matches.len() {
            0 => Err(RepoError::NotFound),
            1 => Ok(matches.into_iter().next().expect("single project")),
            _ => Err(RepoError::BadInput(format!(
                "project slug '{slug}' is ambiguous"
            ))),
        }
    }

    fn get_project_by_user_namespace_and_slug(
        &self,
        username: &str,
        slug: &str,
    ) -> Result<Project, RepoError> {
        let user = self
            .get_user_by_username(username)?
            .ok_or(RepoError::NotFound)?;

        self.projects
            .values()
            .find(|project| {
                project.group_id.is_none()
                    && project.owner_id == Some(user.id)
                    && project.slug == slug
            })
            .cloned()
            .ok_or(RepoError::NotFound)
    }

    fn get_project_by_group_namespace_and_slug(
        &self,
        group_slug: &str,
        slug: &str,
    ) -> Result<Project, RepoError> {
        let group = self.get_group_by_slug(group_slug)?;

        self.projects
            .values()
            .find(|project| project.group_id == Some(group.id) && project.slug == slug)
            .cloned()
            .ok_or(RepoError::NotFound)
    }

    fn insert_new_project(&mut self, _new: &NewProjectRow) -> Result<i32, RepoError> {
        let duplicate_slug = self
            .projects
            .values()
            .any(|project| project.slug == _new.slug);
        if duplicate_slug {
            return Err(RepoError::Duplicate("project slug is already used".into()));
        }

        let id = self.projects.keys().max().map(|i| i + 1).unwrap_or(1);
        let now = epoch();
        let proj = Project {
            id,
            name: _new.name.clone(),
            slug: _new.slug.clone(),
            description: _new.description.clone(),
            creation_date: Some(now),
            update_date: Some(now),
            owner_id: _new.owner_id,
            status: _new.status,
            group_id: _new.group_id,
            archived_at: None,
            archived_by: None,
        };
        self.projects.insert(id, proj);
        Ok(id)
    }

    fn set_project_archived(
        &mut self,
        project_id: i32,
        archived_at: Option<chrono::NaiveDateTime>,
        archived_by: Option<i32>,
    ) -> Result<(), RepoError> {
        let project = self
            .projects
            .get_mut(&project_id)
            .ok_or(RepoError::NotFound)?;
        project.archived_at = archived_at;
        project.archived_by = archived_by;
        Ok(())
    }

    fn edit_project(
        &mut self,
        _project_id: i32,
        _update: &UpdateProject,
    ) -> Result<bool, RepoError> {
        let current_slug = self
            .projects
            .get(&_project_id)
            .map(|project| project.slug.clone())
            .ok_or(RepoError::NotFound)?;
        let next_slug = _update.slug.clone().unwrap_or(current_slug);
        let duplicate_slug = self
            .projects
            .values()
            .any(|project| project.id != _project_id && project.slug == next_slug);
        if duplicate_slug {
            return Err(RepoError::Duplicate("project slug is already used".into()));
        }

        match self.projects.get_mut(&_project_id) {
            Some(proj) => {
                proj.name = _update.name.clone();
                proj.description = _update.description.clone();
                proj.owner_id = _update.owner_id;
                if let Some(status) = _update.status {
                    proj.status = status;
                }
                proj.slug = next_slug;
                proj.group_id = _update.group_id;
                proj.update_date = Some(epoch());
                Ok(true)
            }
            None => Err(RepoError::NotFound),
        }
    }

    fn delete_project(
        &mut self,
        project_id: i32,
    ) -> Result<crate::repository::ProjectPurge, RepoError> {
        let project = self
            .projects
            .remove(&project_id)
            .ok_or(RepoError::NotFound)?;
        let req_ids: std::collections::HashSet<i32> = self
            .requirements
            .values()
            .filter(|r| r.project_id == project_id)
            .map(|r| r.id)
            .collect();
        let ver_ids: std::collections::HashSet<i32> = self
            .verifications
            .values()
            .filter(|v| v.project_id == project_id)
            .map(|v| v.id)
            .collect();
        let version_ids: std::collections::HashSet<i32> = self
            .requirement_versions
            .values()
            .filter(|v| req_ids.contains(&v.requirement_id))
            .map(|v| v.id)
            .collect();
        let baseline_ids: std::collections::HashSet<i32> = self
            .baselines
            .iter()
            .filter(|b| b.project_id == project_id)
            .map(|b| b.id)
            .collect();
        let project_attachments: Vec<&crate::models::Attachment> = self
            .attachments
            .iter()
            .filter(|a| a.project_id == project_id)
            .collect();
        let attachments = project_attachments.len() as i64;
        let mut attachment_blobs: Vec<String> = project_attachments
            .iter()
            .map(|a| a.sha256.clone())
            .collect();
        attachment_blobs.sort();
        attachment_blobs.dedup();
        let member_ids: Vec<i32> = self
            .project_members
            .iter()
            .filter(|m| m.project_id == project_id)
            .map(|m| m.user_id)
            .collect();
        let purge = crate::repository::ProjectPurge {
            project,
            requirements: req_ids.len() as i64,
            verifications: ver_ids.len() as i64,
            baselines: baseline_ids.len() as i64,
            attachments,
            attachment_blobs,
            member_ids,
        };

        self.baseline_requirements
            .retain(|b| !baseline_ids.contains(&b.baseline_id));
        self.baseline_traceability
            .retain(|b| !baseline_ids.contains(&b.baseline_id));
        self.baseline_verifications
            .retain(|b| !baseline_ids.contains(&b.baseline_id));
        self.baseline_attachments
            .retain(|(b, _)| !baseline_ids.contains(b));
        self.baselines.retain(|b| b.project_id != project_id);
        self.saved_views.retain(|v| v.project_id != project_id);
        self.attachments.retain(|a| a.project_id != project_id);
        self.project_storage_quotas.remove(&project_id);
        self.verification_controls
            .retain(|_, c| c.project_id != project_id);
        self.requirement_compliance
            .retain(|_, c| c.project_id != project_id);
        self.matrices.retain(|m| m.project_id != project_id);
        self.requirement_version_links
            .retain(|l| l.project_id != project_id);
        self.requirement_comments
            .retain(|c| !req_ids.contains(&c.requirement_id));
        self.custom_field_values
            .retain(|(v, _, _)| !version_ids.contains(v));
        self.requirement_verification_methods
            .retain(|(r, _)| !req_ids.contains(r));
        self.requirement_versions
            .retain(|_, v| !req_ids.contains(&v.requirement_id));
        self.requirements.retain(|_, r| r.project_id != project_id);
        self.verifications.retain(|_, v| v.project_id != project_id);
        self.custom_field_definitions
            .retain(|_, d| d.project_id != project_id);
        self.categories.retain(|_, c| c.project_id != project_id);
        self.applicability.retain(|_, a| a.project_id != project_id);
        self.requirement_statuses
            .retain(|_, st| st.project_id != project_id);
        self.statuses.retain(|_, st| st.project_id != project_id);
        self.verification_statuses
            .retain(|_, st| st.project_id != project_id);
        self.verification_methods
            .retain(|_, m| m.project_id != project_id);
        self.project_members.retain(|m| m.project_id != project_id);
        self.project_reviewers.remove(&project_id);
        self.notifications
            .retain(|n| n.project_id != Some(project_id));
        self.notification_preferences
            .retain(|n| n.project_id != project_id);
        self.api_tokens
            .retain(|_, (_, scope)| *scope != Some(project_id));
        for log in self
            .logs
            .iter_mut()
            .filter(|l| l.project_id == Some(project_id))
        {
            log.project_id = None;
        }
        Ok(purge)
    }
}

impl MatrixRepository for DieselRepoMock {
    fn get_matrix_by_project(&self, project_id: i32) -> Result<Vec<MatrixLink>, RepoError> {
        Ok(self
            .matrices
            .iter()
            .filter(|m| m.project_id == project_id)
            .cloned()
            .collect())
    }

    fn insert_new_matrix_item(&mut self, new: &NewMatrixLink) -> Result<(), RepoError> {
        // Mirror the DB trigger: requirement and test must both belong to matrix.project_id
        if let Some(req) = self.requirements.get(&new.req_id)
            && req.project_id != new.project_id
        {
            return Err(RepoError::CrossProjectViolation(format!(
                "requirement {} belongs to project {} but matrix row declares project_id={}",
                new.req_id, req.project_id, new.project_id
            )));
        }
        if let Some(verification) = self.verifications.get(&new.verification_id)
            && verification.project_id != new.project_id
        {
            return Err(RepoError::CrossProjectViolation(format!(
                "verification {} belongs to project {} but matrix row declares project_id={}",
                new.verification_id, verification.project_id, new.project_id
            )));
        }
        self.matrices.push(MatrixLink {
            req_id: new.req_id,
            verification_id: new.verification_id,
            creation_date: epoch(),
            project_id: new.project_id,
            suspect: false,
            suspect_at: None,
            suspect_reason: None,
            cleared_by: None,
            cleared_at: None,
            triggering_version_id: new.triggering_version_id,
            triggering_user_id: new.triggering_user_id,
        });
        Ok(())
    }

    fn mark_links_suspect_for_requirement(
        &mut self,
        requirement_id: i32,
        reason: &str,
        triggering_version_id: Option<i32>,
        triggering_user_id: Option<i32>,
    ) -> Result<Vec<i32>, RepoError> {
        let now = epoch();
        let mut project_ids = Vec::new();
        for link in self.matrices.iter_mut() {
            if link.req_id == requirement_id {
                link.suspect = true;
                link.suspect_at = Some(now);
                link.suspect_reason = Some(reason.to_string());
                link.cleared_by = None;
                link.cleared_at = None;
                link.triggering_version_id = triggering_version_id;
                link.triggering_user_id = triggering_user_id;
                if !project_ids.contains(&link.project_id) {
                    project_ids.push(link.project_id);
                }
            }
        }
        for link in self.use_case_links.iter_mut() {
            if link.requirement_id == Some(requirement_id) {
                link.suspect = true;
                link.suspect_at = Some(now);
                link.suspect_reason = Some(reason.to_string());
                link.cleared_by = None;
                link.cleared_at = None;
                link.triggering_version_id = triggering_version_id;
                link.triggering_user_id = triggering_user_id;
            }
        }
        Ok(project_ids)
    }

    fn clear_suspect(
        &mut self,
        req_id: i32,
        test_id: i32,
        cleared_by_user_id: i32,
    ) -> Result<(bool, Option<i32>), RepoError> {
        let now = epoch();
        for link in self.matrices.iter_mut() {
            if link.req_id == req_id && link.verification_id == test_id {
                link.suspect = false;
                link.suspect_at = None;
                link.suspect_reason = None;
                link.cleared_by = Some(cleared_by_user_id);
                link.cleared_at = Some(now);
                return Ok((true, Some(link.project_id)));
            }
        }
        Ok((false, None))
    }
}

impl crate::repository::CustomFieldRepository for DieselRepoMock {
    fn list_custom_field_definitions_by_project(
        &self,
        project_id: i32,
    ) -> Result<Vec<CustomFieldDefinition>, RepoError> {
        let mut defs: Vec<_> = self
            .custom_field_definitions
            .values()
            .filter(|d| d.project_id == project_id)
            .cloned()
            .collect();
        defs.sort_by_key(|d| (d.sort_order, d.id));
        Ok(defs)
    }

    fn get_custom_field_definition_by_id(
        &self,
        id: i32,
    ) -> Result<CustomFieldDefinition, RepoError> {
        self.custom_field_definitions
            .get(&id)
            .cloned()
            .ok_or(RepoError::NotFound)
    }

    fn create_custom_field_definition(
        &mut self,
        project_id: i32,
        payload: &CustomFieldDefinitionPayload,
    ) -> Result<i32, RepoError> {
        let id = self.next_custom_field_id;
        self.next_custom_field_id += 1;
        let enum_values = payload
            .enum_values
            .as_ref()
            .map(|v| serde_json::to_value(v).unwrap());
        let def = CustomFieldDefinition {
            id,
            project_id,
            label: payload.label.trim().to_string(),
            field_type: payload.field_type.trim().to_lowercase(),
            enum_values,
            sort_order: payload.sort_order.unwrap_or(0),
            created_at: epoch(),
        };
        self.custom_field_definitions.insert(id, def);
        Ok(id)
    }

    fn update_custom_field_definition(
        &mut self,
        id: i32,
        payload: &CustomFieldDefinitionPayload,
    ) -> Result<(), RepoError> {
        let def = self
            .custom_field_definitions
            .get_mut(&id)
            .ok_or(RepoError::NotFound)?;
        def.label = payload.label.trim().to_string();
        def.field_type = payload.field_type.trim().to_lowercase();
        def.enum_values = payload
            .enum_values
            .as_ref()
            .map(|v| serde_json::to_value(v).unwrap());
        def.sort_order = payload.sort_order.unwrap_or(0);
        Ok(())
    }

    fn count_requirement_versions_using_field(&self, field_id: i32) -> Result<i64, RepoError> {
        let count = self
            .custom_field_values
            .iter()
            .filter(|(_, fid, _)| *fid == field_id)
            .count();
        Ok(count as i64)
    }

    fn delete_custom_field_definition(&mut self, id: i32) -> Result<(), RepoError> {
        self.custom_field_definitions
            .remove(&id)
            .map(|_| ())
            .ok_or(RepoError::NotFound)?;
        // Simulate DB ON DELETE CASCADE: remove all values for this field.
        self.custom_field_values
            .retain(|(_, field_id, _)| *field_id != id);
        Ok(())
    }

    fn get_custom_field_values_for_version(
        &self,
        version_id: i32,
    ) -> Result<Vec<crate::models::CustomFieldValueDisplay>, RepoError> {
        let defs = &self.custom_field_definitions;
        let values: Vec<_> = self
            .custom_field_values
            .iter()
            .filter(|(vid, _, _)| *vid == version_id)
            .filter_map(|(_, fid, value)| {
                defs.get(fid)
                    .map(|d| crate::models::CustomFieldValueDisplay {
                        field_id: d.id,
                        label: d.label.clone(),
                        value: value.clone(),
                    })
            })
            .collect();
        Ok(values)
    }

    fn set_custom_field_values_for_version(
        &mut self,
        version_id: i32,
        values: &[(i32, Option<String>)],
    ) -> Result<(), RepoError> {
        // Mirror the DB trigger: custom field definitions must belong to the same
        // project as the requirement version.
        let ver_project: Option<i32> = self
            .requirement_versions
            .get(&version_id)
            .and_then(|rv| self.requirements.get(&rv.requirement_id))
            .map(|r| r.project_id);
        if let Some(req_project) = ver_project {
            for &(field_id, _) in values {
                if field_id <= 0 {
                    continue;
                }
                if let Some(def) = self.custom_field_definitions.get(&field_id)
                    && def.project_id != req_project
                {
                    return Err(RepoError::CrossProjectViolation(format!(
                        "requirement version {} (project {}) cannot use custom field definition {} from project {}",
                        version_id, req_project, field_id, def.project_id
                    )));
                }
            }
        }
        self.custom_field_values
            .retain(|(vid, _, _)| *vid != version_id);
        for &(field_id, ref value) in values {
            if field_id > 0 {
                self.custom_field_values
                    .push((version_id, field_id, value.clone()));
            }
        }
        Ok(())
    }
}

impl crate::repository::BaselineRepository for DieselRepoMock {
    fn create_baseline(
        &mut self,
        project_id: i32,
        created_by: i32,
        payload: &crate::models::NewBaseline,
    ) -> Result<crate::models::Baseline, RepoError> {
        if self.force_err {
            return Err(RepoError::Db(diesel::result::Error::RollbackTransaction));
        }
        let id = self.next_baseline_id;
        self.next_baseline_id += 1;
        let mut source_def = None;
        if let Some(view_id) = payload.saved_view_id {
            let view = self
                .saved_views
                .iter()
                .find(|v| v.id == view_id)
                .cloned()
                .ok_or(RepoError::NotFound)?;
            if view.project_id != project_id {
                return Err(RepoError::BadInput(
                    "saved view does not belong to this project".into(),
                ));
            }
            source_def = Some(view.definition.clone());
            self.lock_saved_view(view_id)?;
        }
        let baseline = crate::models::Baseline {
            id,
            project_id,
            name: payload.name.clone(),
            description: payload.description.clone(),
            created_at: epoch(),
            created_by,
            source_saved_view_id: payload.saved_view_id,
            source_view_definition: source_def.clone(),
        };
        self.baselines.push(baseline.clone());
        let mut reqs: Vec<_> = self
            .requirements
            .values()
            .filter(|r| r.project_id == project_id)
            .cloned()
            .collect();
        if let Some(def) = source_def.as_ref() {
            reqs = crate::saved_view_definition::filter_requirements_by_definition(reqs, def);
        }
        for req in reqs {
            if let Some(version_id) = req.current_version_id {
                self.baseline_requirements
                    .push(crate::models::BaselineRequirement {
                        baseline_id: id,
                        requirement_id: req.id,
                        version_id,
                    });
            }
        }
        for use_case in self.use_cases.iter().filter(|u| u.project_id == project_id) {
            let Some(version_id) = use_case.current_version_id else {
                continue;
            };
            self.baseline_use_cases.push(BaselineUseCase {
                baseline_id: id,
                use_case_id: use_case.id,
                version_id,
            });
            for link in self
                .use_case_links
                .iter()
                .filter(|l| l.use_case_id == use_case.id)
            {
                self.baseline_use_case_links.push(BaselineUseCaseLink {
                    id: self.baseline_use_case_links.len() as i32 + 1,
                    baseline_id: id,
                    use_case_id: link.use_case_id,
                    element_id: link.element_id.clone(),
                    requirement_id: link.requirement_id,
                    verification_id: link.verification_id,
                    suspect: link.suspect,
                });
            }
        }
        for link in self.matrices.iter().filter(|m| m.project_id == project_id) {
            self.baseline_traceability
                .push(crate::models::BaselineTraceability {
                    baseline_id: id,
                    requirement_id: link.req_id,
                    verification_id: link.verification_id,
                    suspect: link.suspect,
                    suspect_at: link.suspect_at,
                    suspect_reason: link.suspect_reason.clone(),
                });
        }
        for v in self
            .verifications
            .values()
            .filter(|v| v.project_id == project_id)
        {
            self.baseline_verifications
                .push(crate::models::BaselineVerification {
                    baseline_id: id,
                    verification_id: v.id,
                    name: v.name.clone(),
                    reference_code: v.reference_code.clone(),
                    description: v.description.clone(),
                    source: v.source.clone(),
                    status_id: v.status_id,
                    parent_id: v.parent_id,
                    project_id: v.project_id,
                    verification_method_id: v.verification_method_id,
                    author_id: v.author_id,
                    reviewer_id: v.reviewer_id,
                });
        }
        let included: std::collections::HashSet<i32> = self
            .baseline_requirements
            .iter()
            .filter(|br| br.baseline_id == id)
            .map(|br| br.requirement_id)
            .collect();
        for a in self.attachments.iter().filter(|a| {
            a.project_id == project_id
                && a.deleted_at.is_none()
                && (a.entity_type == "verification"
                    || (a.entity_type == "requirement" && included.contains(&a.entity_id)))
        }) {
            self.baseline_attachments.push((id, a.id));
        }
        Ok(baseline)
    }

    fn list_baselines_by_project(
        &self,
        project_id: i32,
    ) -> Result<Vec<crate::models::Baseline>, RepoError> {
        Ok(self
            .baselines
            .iter()
            .filter(|b| b.project_id == project_id)
            .cloned()
            .collect())
    }

    fn get_baseline_by_id(&self, baseline_id: i32) -> Result<crate::models::Baseline, RepoError> {
        self.baselines
            .iter()
            .find(|b| b.id == baseline_id)
            .cloned()
            .ok_or(RepoError::NotFound)
    }

    fn get_requirements_for_baseline(
        &self,
        baseline_id: i32,
    ) -> Result<Vec<Requirement>, RepoError> {
        let mut out = Vec::new();
        for br in self
            .baseline_requirements
            .iter()
            .filter(|br| br.baseline_id == baseline_id)
        {
            let req = self
                .requirements
                .get(&br.requirement_id)
                .ok_or(RepoError::NotFound)?;
            let version = self
                .requirement_versions
                .get(&br.version_id)
                .ok_or(RepoError::NotFound)?;
            out.push(Requirement {
                id: req.id,
                current_version_id: Some(version.id),
                same_as_current: Some(req.current_version_id == Some(version.id)),
                title: version.title.clone(),
                description: version.description.clone(),
                status_id: version.status_id,
                author_id: version.author_id,
                reviewer_id: version.reviewer_id,
                reference_code: req.reference_code.clone(),
                category_id: version.category_id,
                parent_id: None, // populated from requirement_version_links by service/decorator layer
                creation_date: req.creation_date,
                update_date: version.created_at,
                deadline_date: version.deadline_date,
                applicability_id: version.applicability_id,
                justification: version.justification.clone(),
                project_id: req.project_id,
                approval_state: version.approval_state.clone(),
                approved_by: version.approved_by,
                approved_at: version.approved_at,
                custom_fields: None,
            });
        }
        Ok(out)
    }

    fn get_baseline_requirement_version_id(
        &self,
        baseline_id: i32,
        requirement_id: i32,
    ) -> Result<Option<i32>, RepoError> {
        Ok(self
            .baseline_requirements
            .iter()
            .find(|br| br.baseline_id == baseline_id && br.requirement_id == requirement_id)
            .map(|br| br.version_id))
    }

    fn get_baseline_traceability(
        &self,
        baseline_id: i32,
    ) -> Result<Vec<crate::models::BaselineTraceability>, RepoError> {
        Ok(self
            .baseline_traceability
            .iter()
            .filter(|bt| bt.baseline_id == baseline_id)
            .cloned()
            .collect())
    }

    fn get_verifications_for_baseline(
        &self,
        baseline_id: i32,
    ) -> Result<Vec<crate::models::BaselineVerification>, RepoError> {
        Ok(self
            .baseline_verifications
            .iter()
            .filter(|bv| bv.baseline_id == baseline_id)
            .cloned()
            .collect())
    }
}

impl crate::repository::SavedViewRepository for DieselRepoMock {
    fn list_saved_views_for_user(
        &self,
        project_id: i32,
        user_id: i32,
    ) -> Result<Vec<crate::models::SavedView>, RepoError> {
        Ok(self
            .saved_views
            .iter()
            .filter(|v| {
                v.project_id == project_id
                    && (v.visibility == "shared"
                        || (v.visibility == "private" && v.owner_id == user_id))
            })
            .cloned()
            .collect())
    }

    fn get_saved_view_by_id(&self, id: i32) -> Result<crate::models::SavedView, RepoError> {
        self.saved_views
            .iter()
            .find(|v| v.id == id)
            .cloned()
            .ok_or(RepoError::NotFound)
    }

    fn create_saved_view(
        &mut self,
        project_id: i32,
        owner_id: i32,
        payload: &crate::models::SavedViewPayload,
    ) -> Result<crate::models::SavedView, RepoError> {
        let visibility = crate::saved_view_definition::validate_visibility(&payload.visibility)?;
        let definition =
            crate::saved_view_definition::validate_saved_view_definition(&payload.definition)?;
        let name = payload.name.trim().to_string();
        if name.is_empty() {
            return Err(RepoError::BadInput("name is required".into()));
        }
        let id = self.next_saved_view_id;
        self.next_saved_view_id += 1;
        let now = epoch();
        let view = crate::models::SavedView {
            id,
            project_id,
            owner_id,
            name,
            description: payload
                .description
                .as_ref()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty()),
            visibility,
            definition,
            locked: false,
            locked_at: None,
            created_at: now,
            updated_at: now,
        };
        self.saved_views.push(view.clone());
        Ok(view)
    }

    fn update_saved_view(
        &mut self,
        id: i32,
        payload: &crate::models::SavedViewPayload,
    ) -> Result<crate::models::SavedView, RepoError> {
        let existing = self.get_saved_view_by_id(id)?;
        if existing.locked {
            return Err(RepoError::BadInput(
                "Saved views used in a baseline are immutable".into(),
            ));
        }
        let visibility = crate::saved_view_definition::validate_visibility(&payload.visibility)?;
        let definition =
            crate::saved_view_definition::validate_saved_view_definition(&payload.definition)?;
        let name = payload.name.trim().to_string();
        if name.is_empty() {
            return Err(RepoError::BadInput("name is required".into()));
        }
        let view = self
            .saved_views
            .iter_mut()
            .find(|v| v.id == id)
            .ok_or(RepoError::NotFound)?;
        view.name = name;
        view.description = payload
            .description
            .as_ref()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        view.visibility = visibility;
        view.definition = definition;
        view.updated_at = epoch();
        Ok(view.clone())
    }

    fn delete_saved_view(&mut self, id: i32) -> Result<(), RepoError> {
        let existing = self.get_saved_view_by_id(id)?;
        if existing.locked {
            return Err(RepoError::BadInput(
                "Saved views used in a baseline are immutable".into(),
            ));
        }
        let before = self.saved_views.len();
        self.saved_views.retain(|v| v.id != id);
        if self.saved_views.len() == before {
            return Err(RepoError::NotFound);
        }
        Ok(())
    }

    fn lock_saved_view(&mut self, id: i32) -> Result<(), RepoError> {
        let view = self
            .saved_views
            .iter_mut()
            .find(|v| v.id == id)
            .ok_or(RepoError::NotFound)?;
        view.locked = true;
        view.locked_at = Some(epoch());
        view.updated_at = epoch();
        Ok(())
    }
}

impl ProjectMembersRepository for DieselRepoMock {
    fn project_is_archived(&self, project_id: i32) -> Result<bool, RepoError> {
        Ok(self
            .projects
            .get(&project_id)
            .is_some_and(|p| p.archived_at.is_some()))
    }

    fn get_members_by_project(&self, project_id: i32) -> Result<Vec<ProjectMember>, RepoError> {
        Ok(self
            .project_members
            .iter()
            .filter(|pm| pm.project_id == project_id)
            .cloned()
            .collect())
    }

    fn get_projects_for_user(&self, user_id: i32) -> Result<Vec<ProjectMember>, RepoError> {
        Ok(self
            .project_members
            .iter()
            .filter(|pm| pm.user_id == user_id)
            .cloned()
            .collect())
    }

    fn add_project_member(&mut self, new: &NewProjectMember) -> Result<(), RepoError> {
        if self.force_err {
            return Err(RepoError::Db(diesel::result::Error::RollbackTransaction));
        }

        self.project_members
            .retain(|pm| !(pm.project_id == new.project_id && pm.user_id == new.user_id));
        self.project_members.push(ProjectMember {
            project_id: new.project_id,
            user_id: new.user_id,
            role: new.role,
            created_at: epoch(),
            updated_at: epoch(),
        });
        Ok(())
    }

    fn update_project_member_role(
        &mut self,
        project_id: i32,
        id: i32,
        role: i32,
    ) -> Result<(), RepoError> {
        if self.force_err {
            return Err(RepoError::Db(diesel::result::Error::RollbackTransaction));
        }

        match self
            .project_members
            .iter_mut()
            .find(|pm| pm.project_id == project_id && pm.user_id == id)
        {
            Some(pm) => {
                pm.role = role;
                pm.updated_at = epoch();
                Ok(())
            }
            None => Err(RepoError::NotFound),
        }
    }

    fn remove_project_member(&mut self, project_id: i32, id: i32) -> Result<(), RepoError> {
        let len_before = self.project_members.len();
        self.project_members
            .retain(|pm| !(pm.project_id == project_id && pm.user_id == id));
        if self.project_members.len() == len_before {
            Err(RepoError::NotFound)
        } else {
            if let Some(ids) = self.project_reviewers.get_mut(&project_id) {
                ids.retain(|&uid| uid != id);
            }
            self.notification_preferences
                .retain(|p| !(p.project_id == project_id && p.user_id == id));
            Ok(())
        }
    }
}

impl ProjectReviewersRepository for DieselRepoMock {
    fn is_project_reviewer(&self, project_id: i32, user_id: i32) -> Result<bool, RepoError> {
        Ok(self
            .project_reviewers
            .get(&project_id)
            .map(|ids| ids.contains(&user_id))
            .unwrap_or(false))
    }

    fn list_project_reviewer_ids(&self, project_id: i32) -> Result<Vec<i32>, RepoError> {
        Ok(self
            .project_reviewers
            .get(&project_id)
            .cloned()
            .unwrap_or_default())
    }

    fn replace_project_reviewers(
        &mut self,
        project_id: i32,
        user_ids: &[i32],
    ) -> Result<(), RepoError> {
        for &uid in user_ids {
            let ok = self
                .project_members
                .iter()
                .any(|pm| pm.project_id == project_id && pm.user_id == uid);
            if !ok {
                return Err(RepoError::BadInput(format!(
                    "user {uid} is not a member of project {project_id}"
                )));
            }
        }
        self.project_reviewers.insert(project_id, user_ids.to_vec());
        Ok(())
    }
}

impl LogRepository for DieselRepoMock {
    fn insert_log(&mut self, new_log: &NewLog) -> Result<(), RepoError> {
        let id = self.logs.len() as i32 + 1;
        self.logs.push(Log {
            log_id: id,
            created_at: epoch(),
            user_id: new_log.user_id,
            entity_type: new_log.entity_type.clone(),
            entity_id: new_log.entity_id,
            action_type: new_log.action_type.clone(),
            description: new_log.description.clone(),
            project_id: new_log.project_id,
            old_values: new_log.old_values.clone(),
            new_values: new_log.new_values.clone(),
            ip_address: new_log.ip_address.clone(),
            user_agent: new_log.user_agent.clone(),
        });
        Ok(())
    }

    fn get_logs_recent(&self, limit: i64) -> Result<Vec<Log>, RepoError> {
        Ok(self
            .logs
            .iter()
            .rev()
            .take(limit as usize)
            .cloned()
            .collect())
    }

    fn get_logs_by_entity(&self, entity_type: &str, entity_id: i32) -> Result<Vec<Log>, RepoError> {
        Ok(self
            .logs
            .iter()
            .filter(|l| l.entity_type == entity_type && l.entity_id == Some(entity_id))
            .cloned()
            .collect())
    }

    fn get_logs_filtered(
        &self,
        query: &crate::repository::LogListQuery,
    ) -> Result<(Vec<Log>, i64), RepoError> {
        let mut logs: Vec<Log> = self
            .logs
            .iter()
            .filter(|l| log_matches(l, query))
            .cloned()
            .collect();
        logs.sort_by(|a, b| {
            b.created_at
                .cmp(&a.created_at)
                .then(b.log_id.cmp(&a.log_id))
        });
        let total = logs.len() as i64;
        let start = query.offset.max(0) as usize;
        let limit = query.limit.max(0) as usize;
        let page = if start >= logs.len() {
            Vec::new()
        } else {
            logs.into_iter().skip(start).take(limit).collect()
        };
        Ok((page, total))
    }

    fn cleanup_logs(&mut self, days: i64) -> Result<usize, RepoError> {
        let cutoff = chrono::Utc::now().naive_utc() - chrono::Duration::days(days);
        let before = self.logs.len();
        self.logs.retain(|l| l.created_at >= cutoff);
        Ok(before - self.logs.len())
    }

    fn get_log_stats(
        &self,
        query: &crate::repository::LogListQuery,
        top: i64,
    ) -> Result<crate::repository::LogStats, RepoError> {
        use std::collections::{BTreeMap, HashMap};

        let matching: Vec<&Log> = self.logs.iter().filter(|l| log_matches(l, query)).collect();
        let mut by_day: BTreeMap<chrono::NaiveDate, i64> = BTreeMap::new();
        let mut by_action: HashMap<String, i64> = HashMap::new();
        let mut by_user: HashMap<i32, i64> = HashMap::new();
        for l in &matching {
            *by_day.entry(l.created_at.date()).or_default() += 1;
            *by_action.entry(l.action_type.clone()).or_default() += 1;
            *by_user.entry(l.user_id).or_default() += 1;
        }

        fn ranked<K: Ord>(counts: HashMap<K, i64>, top: i64) -> Vec<(K, i64)> {
            let mut v: Vec<(K, i64)> = counts.into_iter().collect();
            v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
            v.truncate(top.max(0) as usize);
            v
        }

        Ok(crate::repository::LogStats {
            total: matching.len() as i64,
            active_users: by_user.len() as i64,
            by_day: by_day.into_iter().collect(),
            by_action: ranked(by_action, top),
            by_user: ranked(by_user, top),
        })
    }
}

/// In-memory equivalent of the Diesel `apply_log_filters`.
fn log_matches(l: &Log, query: &crate::repository::LogListQuery) -> bool {
    query
        .entity_type
        .as_ref()
        .map(|v| l.entity_type == *v)
        .unwrap_or(true)
        && query
            .entity_id
            .map(|id| l.entity_id == Some(id))
            .unwrap_or(true)
        && query.user_id.map(|id| l.user_id == id).unwrap_or(true)
        && query
            .action_type
            .as_ref()
            .map(|v| l.action_type == *v)
            .unwrap_or(true)
        && query
            .project_id
            .map(|id| l.project_id == Some(id))
            .unwrap_or(true)
        && query.since.map(|t| l.created_at >= t).unwrap_or(true)
        && query.until.map(|t| l.created_at <= t).unwrap_or(true)
}

impl DieselRepoMock {
    fn discussion_comment(
        &self,
        target: DiscussionTarget,
    ) -> Result<(i32, usize, CommentRevision), RepoError> {
        let project_id = match target.kind {
            DiscussionKind::Requirement => self.get_requirement_by_id(target.parent_id)?.project_id,
            DiscussionKind::UseCase => self.get_use_case(target.parent_id)?.project_id,
        };
        if project_id != target.project_id {
            return Err(RepoError::NotFound);
        }
        macro_rules! find {
            ($comments:ident, $parent_id:ident, $version_id:ident, $element:expr) => {{
                let (index, comment) = self
                    .$comments
                    .iter()
                    .enumerate()
                    .find(|(_, c)| c.id == target.comment_id && c.$parent_id == target.parent_id)
                    .ok_or(RepoError::NotFound)?;
                let latest = self
                    .discussion_revisions
                    .get(&(target.kind, target.comment_id))
                    .and_then(|history| history.last())
                    .cloned()
                    .unwrap_or_else(|| CommentRevision {
                        revision: comment.revision.unwrap_or(1),
                        body: Some(comment.body.clone()),
                        actor_id: comment.author_id,
                        recorded_at: comment.created_at,
                        version_id: comment.$version_id,
                        element_id: $element(comment),
                        operation: "created".into(),
                    });
                Ok((comment.author_id, index, latest))
            }};
        }
        match target.kind {
            DiscussionKind::Requirement => find!(
                requirement_comments,
                requirement_id,
                requirement_version_id,
                |_: &RequirementComment| None
            ),
            DiscussionKind::UseCase => find!(
                use_case_comments,
                use_case_id,
                use_case_version_id,
                |c: &UseCaseComment| c.element_id.clone()
            ),
        }
    }
}

impl DiscussionRepository for DieselRepoMock {
    fn mutate_comment(
        &mut self,
        actor: &DiscussionActor,
        target: DiscussionTarget,
        expected_revision: i32,
        change: CommentChange<'_>,
    ) -> Result<(CommentMutation, Vec<NewNotification>), RepoError> {
        use crate::permissions::{Permission, has_permission};

        let user = self.get_user_by_id(actor.user_id)?;
        if self.project_is_archived(target.project_id)? {
            return Err(RepoError::Archived);
        }
        if !has_permission(self, &user, target.project_id, Permission::EditRequirements) {
            return Err(RepoError::Unauthorized);
        }
        let (author, index, current) = self.discussion_comment(target)?;
        let deleting = matches!(change, CommentChange::Delete);
        if author != actor.user_id
            && !(deleting
                && has_permission(self, &user, target.project_id, Permission::ModerateComments))
        {
            return Err(RepoError::Unauthorized);
        }
        if let Some(id) = current.version_id {
            let approval = match target.kind {
                DiscussionKind::Requirement => {
                    let version = self.get_requirement_version_by_id(id)?;
                    if version.requirement_id != target.parent_id {
                        return Err(RepoError::NotFound);
                    }
                    version.approval_state
                }
                DiscussionKind::UseCase => {
                    let version = self.get_use_case_version(id)?;
                    if version.use_case_id != target.parent_id {
                        return Err(RepoError::NotFound);
                    }
                    version.approval_state
                }
            };
            if crate::config::lock_approved_version_comments()
                && approval.eq_ignore_ascii_case("approved")
            {
                return Err(RepoError::Unauthorized);
            }
        }
        check_revision(current.revision, current.body.is_none(), expected_revision)?;
        let body = match change {
            CommentChange::Edit(body) => target.kind.validate_body(body)?,
            CommentChange::Delete => "",
        };

        if current.body.as_deref() == Some(body) && !deleting {
            return Ok((
                CommentMutation {
                    revision: current.revision,
                    body: body.into(),
                    updated_at: (current.revision > 1).then_some(current.recorded_at),
                },
                Vec::new(),
            ));
        }

        self.insert_log(&mutation_log(
            actor,
            target,
            current.revision,
            current.version_id,
            current.element_id.as_deref(),
            deleting,
        ))?;
        let now = chrono::Utc::now().naive_utc();
        let next = CommentRevision {
            revision: current.revision + 1,
            body: (!deleting).then(|| body.to_owned()),
            actor_id: actor.user_id,
            recorded_at: now,
            version_id: current.version_id,
            element_id: current.element_id.clone(),
            operation: if deleting { "deleted" } else { "edited" }.into(),
        };
        let history = self
            .discussion_revisions
            .entry((target.kind, target.comment_id))
            .or_insert_with(|| vec![current]);
        let revision = next.revision;
        history.push(next);
        macro_rules! update {
            ($comment:expr) => {{
                let comment = $comment;
                comment.revision = Some(revision);
                comment.body = body.to_owned();
                if deleting {
                    comment.deleted_at = Some(now);
                } else {
                    comment.updated_at = Some(now);
                }
                comment.updated_at
            }};
        }
        let updated_at = match target.kind {
            DiscussionKind::Requirement => update!(&mut self.requirement_comments[index]),
            DiscussionKind::UseCase => update!(&mut self.use_case_comments[index]),
        };
        Ok((
            CommentMutation {
                revision,
                body: body.to_owned(),
                updated_at,
            },
            Vec::new(),
        ))
    }

    fn comment_history(
        &self,
        actor: &DiscussionActor,
        target: DiscussionTarget,
    ) -> Result<Vec<CommentRevision>, RepoError> {
        use crate::permissions::{Permission, has_permission};

        let user = self.get_user_by_id(actor.user_id)?;
        if !has_permission(
            self,
            &user,
            target.project_id,
            Permission::ViewCommentHistory,
        ) {
            return Err(RepoError::Unauthorized);
        }
        let (_, _, current) = self.discussion_comment(target)?;
        Ok(self
            .discussion_revisions
            .get(&(target.kind, target.comment_id))
            .cloned()
            .unwrap_or_else(|| vec![current]))
    }
}

impl RequirementCommentsRepository for DieselRepoMock {
    fn insert_requirement_comment(
        &mut self,
        new: &NewRequirementComment,
    ) -> Result<RequirementComment, RepoError> {
        if self.force_err {
            return Err(RepoError::Pool("force_err".into()));
        }
        let id = self.next_comment_id;
        self.next_comment_id += 1;
        let comment = RequirementComment {
            id,
            requirement_id: new.requirement_id,
            requirement_version_id: new.requirement_version_id,
            author_id: new.author_id,
            body: new.body.clone(),
            created_at: epoch(),
            revision: None,
            updated_at: None,
            deleted_at: None,
        };
        self.requirement_comments.push(comment.clone());
        Ok(comment)
    }

    fn list_comments_by_requirement(
        &self,
        requirement_id: i32,
        version_id: Option<i32>,
    ) -> Result<Vec<RequirementComment>, RepoError> {
        let mut out: Vec<RequirementComment> = self
            .requirement_comments
            .iter()
            .filter(|c| {
                c.requirement_id == requirement_id
                    && c.deleted_at.is_none()
                    && match version_id {
                        Some(vid) => {
                            c.requirement_version_id.is_none()
                                || c.requirement_version_id == Some(vid)
                        }
                        None => true,
                    }
            })
            .cloned()
            .collect();
        out.sort_by_key(|c| c.created_at);
        Ok(out)
    }
}

impl RequirementVersionLinksRepository for DieselRepoMock {
    fn list_links_by_source_version(
        &self,
        source_version_id: i32,
    ) -> Result<Vec<RequirementVersionLink>, RepoError> {
        let mut out: Vec<_> = self
            .requirement_version_links
            .iter()
            .filter(|l| l.source_version_id == source_version_id)
            .cloned()
            .collect();
        out.sort_by_key(|l| l.created_at);
        Ok(out)
    }

    fn list_links_by_target_version(
        &self,
        target_version_id: i32,
    ) -> Result<Vec<RequirementVersionLink>, RepoError> {
        let mut out: Vec<_> = self
            .requirement_version_links
            .iter()
            .filter(|l| l.target_version_id == target_version_id)
            .cloned()
            .collect();
        out.sort_by_key(|l| l.created_at);
        Ok(out)
    }

    fn list_links_by_project(
        &self,
        project_id: i32,
        source_version_id: Option<i32>,
        target_version_id: Option<i32>,
        link_type: Option<&str>,
    ) -> Result<Vec<RequirementVersionLink>, RepoError> {
        let mut out: Vec<_> = self
            .requirement_version_links
            .iter()
            .filter(|l| {
                l.project_id == project_id
                    && source_version_id.is_none_or(|s| l.source_version_id == s)
                    && target_version_id.is_none_or(|t| l.target_version_id == t)
                    && link_type.is_none_or(|lt| l.link_type.as_str() == lt)
            })
            .cloned()
            .collect();
        out.sort_by_key(|l| l.created_at);
        Ok(out)
    }

    fn insert_requirement_version_link(
        &mut self,
        new: &NewRequirementVersionLink,
    ) -> Result<RequirementVersionLink, RepoError> {
        if self.force_err {
            return Err(RepoError::Pool("force_err".into()));
        }
        // Mirror the DB trigger: source and target versions must share new.project_id
        let src_project = self
            .requirement_versions
            .get(&new.source_version_id)
            .and_then(|rv| self.requirements.get(&rv.requirement_id))
            .map(|r| r.project_id)
            .ok_or(RepoError::NotFound)?;
        let tgt_project = self
            .requirement_versions
            .get(&new.target_version_id)
            .and_then(|rv| self.requirements.get(&rv.requirement_id))
            .map(|r| r.project_id)
            .ok_or(RepoError::NotFound)?;
        if src_project != new.project_id {
            return Err(RepoError::CrossProjectViolation(format!(
                "source version {} belongs to project {} but link declares project_id={}",
                new.source_version_id, src_project, new.project_id
            )));
        }
        if tgt_project != new.project_id {
            return Err(RepoError::CrossProjectViolation(format!(
                "target version {} belongs to project {} but link declares project_id={}",
                new.target_version_id, tgt_project, new.project_id
            )));
        }
        if src_project != tgt_project {
            return Err(RepoError::CrossProjectViolation(format!(
                "source version {} (project {}) and target version {} (project {}) are in different projects",
                new.source_version_id, src_project, new.target_version_id, tgt_project
            )));
        }
        let id = self.next_link_id;
        self.next_link_id += 1;
        let link = RequirementVersionLink {
            id,
            source_version_id: new.source_version_id,
            target_version_id: new.target_version_id,
            link_type: new.link_type.clone(),
            rationale: new.rationale.clone(),
            project_id: new.project_id,
            created_at: epoch(),
            metadata: new.metadata.clone(),
        };
        self.requirement_version_links.push(link.clone());
        Ok(link)
    }

    fn delete_requirement_version_link(
        &mut self,
        link_id: i32,
    ) -> Result<RequirementVersionLink, RepoError> {
        if self.force_err {
            return Err(RepoError::Pool("force_err".into()));
        }
        let pos = self
            .requirement_version_links
            .iter()
            .position(|l| l.id == link_id)
            .ok_or(RepoError::NotFound)?;
        Ok(self.requirement_version_links.remove(pos))
    }

    fn delete_requirement_version_links_by_source_version(
        &mut self,
        source_version_id: i32,
    ) -> Result<Vec<RequirementVersionLink>, RepoError> {
        if self.force_err {
            return Err(RepoError::Pool("force_err".into()));
        }
        let (kept, removed): (Vec<_>, Vec<_>) = self
            .requirement_version_links
            .drain(..)
            .partition(|l| l.source_version_id != source_version_id);
        self.requirement_version_links = kept;
        Ok(removed)
    }

    fn get_requirement_version_link_by_id(
        &self,
        link_id: i32,
    ) -> Result<RequirementVersionLink, RepoError> {
        self.requirement_version_links
            .iter()
            .find(|l| l.id == link_id)
            .cloned()
            .ok_or(RepoError::NotFound)
    }

    fn requirement_ids_for_versions(
        &self,
        version_ids: &[i32],
    ) -> Result<std::collections::HashMap<i32, i32>, RepoError> {
        Ok(version_ids
            .iter()
            .filter_map(|v| {
                self.requirement_versions
                    .get(v)
                    .map(|rv| (*v, rv.requirement_id))
            })
            .collect())
    }
}

impl super::NotificationRepository for DieselRepoMock {
    fn insert_notification(&mut self, new: &NewNotification) -> Result<i32, RepoError> {
        let id = self.next_notification_id;
        self.next_notification_id += 1;
        self.notifications.push(Notification {
            id,
            user_id: new.user_id,
            project_id: new.project_id,
            notification_type: new.notification_type.clone(),
            title: new.title.clone(),
            body: new.body.clone(),
            entity_type: new.entity_type.clone(),
            entity_id: new.entity_id,
            actor_id: new.actor_id,
            read: false,
            emailed: false,
            created_at: chrono::Utc::now().naive_utc(),
        });
        Ok(id)
    }

    fn get_notifications_for_user(
        &self,
        user_id: i32,
        limit: i64,
        unread_only: bool,
    ) -> Result<Vec<Notification>, RepoError> {
        let mut out: Vec<Notification> = self
            .notifications
            .iter()
            .filter(|n| n.user_id == user_id && (!unread_only || !n.read))
            .cloned()
            .collect();
        out.sort_by_key(|b| std::cmp::Reverse(b.created_at));
        out.truncate(limit as usize);
        Ok(out)
    }

    fn count_unread_notifications(&self, user_id: i32) -> Result<i64, RepoError> {
        let count = self
            .notifications
            .iter()
            .filter(|n| n.user_id == user_id && !n.read)
            .count();
        Ok(count as i64)
    }

    fn mark_notification_read(&mut self, id: i32, user_id: i32) -> Result<bool, RepoError> {
        if let Some(n) = self
            .notifications
            .iter_mut()
            .find(|n| n.id == id && n.user_id == user_id)
        {
            n.read = true;
            Ok(true)
        } else {
            Ok(false)
        }
    }

    fn mark_all_read(&mut self, user_id: i32) -> Result<usize, RepoError> {
        let mut count = 0;
        for n in &mut self.notifications {
            if n.user_id == user_id && !n.read {
                n.read = true;
                count += 1;
            }
        }
        Ok(count)
    }

    fn get_notification_preferences(
        &self,
        user_id: i32,
    ) -> Result<Vec<NotificationPreference>, RepoError> {
        Ok(self
            .notification_preferences
            .iter()
            .filter(|p| p.user_id == user_id)
            .cloned()
            .collect())
    }

    fn upsert_notification_preference(
        &mut self,
        pref: &NewNotificationPreference,
    ) -> Result<(), RepoError> {
        if let Some(existing) = self
            .notification_preferences
            .iter_mut()
            .find(|p| p.user_id == pref.user_id && p.project_id == pref.project_id)
        {
            existing.notify_in_app = pref.notify_in_app;
            existing.notify_email = pref.notify_email;
        } else {
            let id = self.next_notification_pref_id;
            self.next_notification_pref_id += 1;
            self.notification_preferences.push(NotificationPreference {
                id,
                user_id: pref.user_id,
                project_id: pref.project_id,
                notify_in_app: pref.notify_in_app,
                notify_email: pref.notify_email,
            });
        }
        Ok(())
    }

    fn delete_notification_preference(
        &mut self,
        user_id: i32,
        project_id: i32,
    ) -> Result<(), RepoError> {
        self.notification_preferences
            .retain(|p| !(p.user_id == user_id && p.project_id == project_id));
        Ok(())
    }

    fn get_project_subscribers(
        &self,
        project_id: i32,
    ) -> Result<Vec<NotificationPreference>, RepoError> {
        Ok(self
            .notification_preferences
            .iter()
            .filter(|p| p.project_id == project_id && p.notify_in_app)
            .cloned()
            .collect())
    }
}

impl DieselRepoMock {
    fn mock_storage_usage(&self, project_id: i32) -> crate::repository::StorageUsage {
        // sha -> (size, live)
        let mut files: HashMap<&str, (i64, bool)> = HashMap::new();
        for a in self
            .attachments
            .iter()
            .filter(|a| a.project_id == project_id)
        {
            let entry = files
                .entry(a.sha256.as_str())
                .or_insert((a.size_bytes, false));
            entry.0 = entry.0.max(a.size_bytes);
            entry.1 |= a.deleted_at.is_none();
        }
        crate::repository::StorageUsage {
            used_bytes: files.values().map(|(size, _)| size).sum(),
            retained_by_baselines_bytes: files
                .values()
                .filter(|(_, live)| !live)
                .map(|(size, _)| size)
                .sum(),
        }
    }
}

impl crate::repository::AttachmentsRepository for DieselRepoMock {
    fn list_attachments(
        &self,
        project_id: i32,
        entity_type: &str,
        entity_id: i32,
    ) -> Result<Vec<crate::models::Attachment>, RepoError> {
        if self.force_err {
            return Err(RepoError::Db(diesel::result::Error::RollbackTransaction));
        }
        let mut rows: Vec<_> = self
            .attachments
            .iter()
            .filter(|a| {
                a.project_id == project_id
                    && a.entity_type == entity_type
                    && a.entity_id == entity_id
                    && a.deleted_at.is_none()
            })
            .cloned()
            .collect();
        rows.sort_by_key(|a| (a.created_at, a.id));
        Ok(rows)
    }

    fn get_attachment(&self, id: i32) -> Result<crate::models::Attachment, RepoError> {
        self.attachments
            .iter()
            .find(|a| a.id == id)
            .cloned()
            .ok_or(RepoError::NotFound)
    }

    fn create_attachment_within_quota(
        &mut self,
        new: &crate::models::NewAttachment,
        quota_bytes: i64,
    ) -> Result<crate::repository::QuotaCheck, RepoError> {
        if !self.projects.contains_key(&new.project_id) {
            return Err(RepoError::NotFound);
        }
        let already_stored = self
            .attachments
            .iter()
            .any(|a| a.project_id == new.project_id && a.sha256 == new.sha256);
        if !already_stored {
            let used = self.mock_storage_usage(new.project_id).used_bytes;
            if used + new.size_bytes > quota_bytes {
                return Ok(crate::repository::QuotaCheck::Exceeded { used_bytes: used });
            }
        }
        let id = self.next_attachment_id;
        self.next_attachment_id += 1;
        let row = crate::models::Attachment {
            id,
            project_id: new.project_id,
            entity_type: new.entity_type.clone(),
            entity_id: new.entity_id,
            sha256: new.sha256.clone(),
            size_bytes: new.size_bytes,
            original_filename: new.original_filename.clone(),
            content_type: new.content_type.clone(),
            uploaded_by: new.uploaded_by,
            created_at: epoch(),
            deleted_at: None,
        };
        self.attachments.push(row.clone());
        Ok(crate::repository::QuotaCheck::Created(row))
    }

    fn soft_delete_attachment(&mut self, id: i32) -> Result<crate::models::Attachment, RepoError> {
        let row = self
            .attachments
            .iter_mut()
            .find(|a| a.id == id && a.deleted_at.is_none())
            .ok_or(RepoError::NotFound)?;
        row.deleted_at = Some(epoch());
        Ok(row.clone())
    }

    fn soft_delete_attachments_for_entity(
        &mut self,
        project_id: i32,
        entity_type: &str,
        entity_id: i32,
    ) -> Result<Vec<crate::models::Attachment>, RepoError> {
        let mut deleted = Vec::new();
        for a in self.attachments.iter_mut().filter(|a| {
            a.project_id == project_id
                && a.entity_type == entity_type
                && a.entity_id == entity_id
                && a.deleted_at.is_none()
        }) {
            a.deleted_at = Some(epoch());
            deleted.push(a.clone());
        }
        Ok(deleted)
    }

    fn purge_attachment_if_unreferenced(&mut self, id: i32) -> Result<Option<String>, RepoError> {
        let row = self.get_attachment(id)?;
        if row.deleted_at.is_none() || self.baseline_attachments.iter().any(|(_, a)| *a == id) {
            return Ok(None);
        }
        self.attachments.retain(|a| a.id != id);
        let still_used = self.attachments.iter().any(|a| a.sha256 == row.sha256);
        Ok((!still_used).then_some(row.sha256))
    }

    fn attachment_blob_in_use(&self, sha256: &str) -> Result<bool, RepoError> {
        Ok(self.attachments.iter().any(|a| a.sha256 == sha256))
    }

    fn project_storage_usage(
        &self,
        project_id: i32,
    ) -> Result<crate::repository::StorageUsage, RepoError> {
        Ok(self.mock_storage_usage(project_id))
    }

    fn get_project_storage_quota(&self, project_id: i32) -> Result<Option<i64>, RepoError> {
        Ok(self.project_storage_quotas.get(&project_id).copied())
    }

    fn set_project_storage_quota(
        &mut self,
        project_id: i32,
        quota_bytes: Option<i64>,
        _updated_by: i32,
    ) -> Result<(), RepoError> {
        match quota_bytes {
            Some(bytes) => {
                self.project_storage_quotas.insert(project_id, bytes);
            }
            None => {
                self.project_storage_quotas.remove(&project_id);
            }
        }
        Ok(())
    }

    fn list_baseline_attachments(
        &self,
        baseline_id: i32,
    ) -> Result<Vec<crate::models::Attachment>, RepoError> {
        let ids: Vec<i32> = self
            .baseline_attachments
            .iter()
            .filter(|(b, _)| *b == baseline_id)
            .map(|(_, a)| *a)
            .collect();
        let mut rows: Vec<_> = self
            .attachments
            .iter()
            .filter(|a| ids.contains(&a.id))
            .cloned()
            .collect();
        rows.sort_by(|a, b| {
            (&a.entity_type, a.entity_id, a.id).cmp(&(&b.entity_type, b.entity_id, b.id))
        });
        Ok(rows)
    }
}

impl crate::repository::VerificationControlRepository for DieselRepoMock {
    fn get_verification_control(
        &self,
        verification_id: i32,
    ) -> Result<Option<VerificationControl>, RepoError> {
        Ok(self.verification_controls.get(&verification_id).cloned())
    }

    fn list_verification_control_by_project(
        &self,
        project_id: i32,
    ) -> Result<Vec<VerificationControl>, RepoError> {
        let mut rows: Vec<_> = self
            .verification_controls
            .values()
            .filter(|c| c.project_id == project_id)
            .cloned()
            .collect();
        rows.sort_by_key(|c| c.verification_id);
        Ok(rows)
    }

    fn upsert_verification_control(
        &mut self,
        control: &VerificationControl,
    ) -> Result<VerificationControl, RepoError> {
        self.verification_controls
            .insert(control.verification_id, control.clone());
        Ok(control.clone())
    }

    fn get_requirement_compliance(
        &self,
        requirement_id: i32,
    ) -> Result<Option<RequirementCompliance>, RepoError> {
        Ok(self.requirement_compliance.get(&requirement_id).cloned())
    }

    fn list_requirement_compliance_by_project(
        &self,
        project_id: i32,
    ) -> Result<Vec<RequirementCompliance>, RepoError> {
        let mut rows: Vec<_> = self
            .requirement_compliance
            .values()
            .filter(|c| c.project_id == project_id)
            .cloned()
            .collect();
        rows.sort_by_key(|c| c.requirement_id);
        Ok(rows)
    }

    fn set_requirement_compliance(
        &mut self,
        compliance: &RequirementCompliance,
    ) -> Result<RequirementCompliance, RepoError> {
        self.requirement_compliance
            .insert(compliance.requirement_id, compliance.clone());
        Ok(compliance.clone())
    }

    fn clear_requirement_compliance(&mut self, requirement_id: i32) -> Result<bool, RepoError> {
        Ok(self
            .requirement_compliance
            .remove(&requirement_id)
            .is_some())
    }
}

impl crate::repository::ReportTemplateRepository for DieselRepoMock {
    fn list_report_templates(&self, project_id: i32) -> Result<Vec<ReportTemplate>, RepoError> {
        let mut rows: Vec<_> = self
            .report_templates
            .iter()
            .filter(|t| t.project_id == project_id)
            .cloned()
            .collect();
        rows.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
        Ok(rows)
    }

    fn get_report_template(&self, id: i32) -> Result<ReportTemplate, RepoError> {
        self.report_templates
            .iter()
            .find(|t| t.id == id)
            .cloned()
            .ok_or(RepoError::NotFound)
    }

    fn create_report_template(
        &mut self,
        template: &ReportTemplateWrite,
    ) -> Result<ReportTemplate, RepoError> {
        let clash = self.report_templates.iter().any(|t| {
            t.project_id == template.project_id
                && t.owner_id == template.owner_id
                && t.name.to_lowercase() == template.name.to_lowercase()
        });
        if clash {
            return Err(RepoError::Duplicate(
                "you already have a report template with this name".into(),
            ));
        }
        let row = ReportTemplate {
            id: self.next_report_template_id,
            project_id: template.project_id,
            owner_id: template.owner_id,
            name: template.name.clone(),
            report_type: template.report_type.clone(),
            visibility: template.visibility.clone(),
            definition: template.definition.clone(),
            created_at: template.updated_at,
            updated_at: template.updated_at,
        };
        self.next_report_template_id += 1;
        self.report_templates.push(row.clone());
        Ok(row)
    }

    fn update_report_template(
        &mut self,
        id: i32,
        template: &ReportTemplateWrite,
    ) -> Result<ReportTemplate, RepoError> {
        let clash = self.report_templates.iter().any(|t| {
            t.id != id
                && t.project_id == template.project_id
                && t.owner_id == template.owner_id
                && t.name.to_lowercase() == template.name.to_lowercase()
        });
        if clash {
            return Err(RepoError::Duplicate(
                "you already have a report template with this name".into(),
            ));
        }
        let row = self
            .report_templates
            .iter_mut()
            .find(|t| t.id == id)
            .ok_or(RepoError::NotFound)?;
        row.name = template.name.clone();
        row.report_type = template.report_type.clone();
        row.visibility = template.visibility.clone();
        row.definition = template.definition.clone();
        row.updated_at = template.updated_at;
        Ok(row.clone())
    }

    fn delete_report_template(&mut self, id: i32) -> Result<(), RepoError> {
        let before = self.report_templates.len();
        self.report_templates.retain(|t| t.id != id);
        if self.report_templates.len() == before {
            return Err(RepoError::NotFound);
        }
        Ok(())
    }
}

impl UseCasesRepository for DieselRepoMock {
    fn list_use_cases_by_project(&self, project_id: i32) -> Result<Vec<UseCase>, RepoError> {
        if self.force_err {
            return Err(RepoError::NotFound);
        }
        let mut list: Vec<UseCase> = self
            .use_cases
            .iter()
            .filter(|u| u.project_id == project_id)
            .cloned()
            .collect();
        list.sort_by(|a, b| a.reference_code.cmp(&b.reference_code));
        Ok(list)
    }

    fn get_use_case(&self, id: i32) -> Result<UseCase, RepoError> {
        self.use_cases
            .iter()
            .find(|u| u.id == id)
            .cloned()
            .ok_or(RepoError::NotFound)
    }

    fn list_use_case_codes(&self, project_id: i32) -> Result<Vec<String>, RepoError> {
        Ok(self
            .use_cases
            .iter()
            .filter(|u| u.project_id == project_id)
            .map(|u| u.reference_code.clone())
            .collect())
    }

    fn create_use_case(
        &mut self,
        new: &NewUseCase,
        draft_document: &serde_json::Value,
    ) -> Result<(UseCase, UseCaseDraft), RepoError> {
        if self
            .use_cases
            .iter()
            .any(|u| u.project_id == new.project_id && u.reference_code == new.reference_code)
        {
            return Err(RepoError::Duplicate(
                "reference_code is already used by a use case in this project".into(),
            ));
        }
        let id = self.next_use_case_id;
        self.next_use_case_id += 1;
        let now = chrono::Utc::now().naive_utc();
        let use_case = UseCase {
            id,
            project_id: new.project_id,
            reference_code: new.reference_code.clone(),
            current_version_id: None,
            created_by: new.created_by,
            created_at: now,
            updated_at: now,
        };
        let draft = UseCaseDraft {
            use_case_id: id,
            base_version_id: None,
            document: draft_document.clone(),
            revision: 1,
            updated_by: new.created_by,
            updated_at: now,
        };
        self.use_cases.push(use_case.clone());
        self.use_case_drafts.push(draft.clone());
        Ok((use_case, draft))
    }

    fn delete_use_case(&mut self, id: i32) -> Result<bool, RepoError> {
        let before = self.use_cases.len();
        self.use_cases.retain(|u| u.id != id);
        self.use_case_versions.retain(|v| v.use_case_id != id);
        self.use_case_drafts.retain(|d| d.use_case_id != id);
        self.use_case_links.retain(|l| l.use_case_id != id);
        self.use_case_comments.retain(|c| c.use_case_id != id);
        Ok(self.use_cases.len() < before)
    }

    fn list_use_case_versions(&self, use_case_id: i32) -> Result<Vec<UseCaseVersion>, RepoError> {
        let mut list: Vec<UseCaseVersion> = self
            .use_case_versions
            .iter()
            .filter(|v| v.use_case_id == use_case_id)
            .cloned()
            .collect();
        list.sort_by_key(|v| std::cmp::Reverse(v.version_number));
        Ok(list)
    }

    fn get_use_case_version(&self, version_id: i32) -> Result<UseCaseVersion, RepoError> {
        self.use_case_versions
            .iter()
            .find(|v| v.id == version_id)
            .cloned()
            .ok_or(RepoError::NotFound)
    }

    fn list_current_use_case_versions(
        &self,
        project_id: i32,
    ) -> Result<Vec<UseCaseVersion>, RepoError> {
        Ok(self
            .use_cases
            .iter()
            .filter(|u| u.project_id == project_id)
            .filter_map(|u| u.current_version_id)
            .filter_map(|id| self.use_case_versions.iter().find(|v| v.id == id).cloned())
            .collect())
    }

    fn set_use_case_version_approval(
        &mut self,
        version_id: i32,
        new_state: &str,
        user_id: i32,
    ) -> Result<UseCaseVersion, RepoError> {
        use crate::status_enums::ApprovalState;
        let version = self
            .use_case_versions
            .iter_mut()
            .find(|v| v.id == version_id)
            .ok_or(RepoError::NotFound)?;
        let current = ApprovalState::from_db_string(&version.approval_state)
            .ok_or_else(|| RepoError::BadInput("invalid approval_state".into()))?;
        let target = ApprovalState::from_db_string(new_state)
            .ok_or_else(|| RepoError::BadInput(format!("invalid approval_state: {new_state}")))?;
        if !current.can_transition_to(target) {
            return Err(RepoError::BadInput(format!(
                "invalid transition: {} -> {}",
                version.approval_state, new_state
            )));
        }
        if current != target {
            let now = chrono::Utc::now().naive_utc();
            version.approval_state = target.to_db_string().to_string();
            match target {
                ApprovalState::Reviewed => {
                    version.reviewed_by = Some(user_id);
                    version.reviewed_at = Some(now);
                }
                ApprovalState::Approved => {
                    version.approved_by = Some(user_id);
                    version.approved_at = Some(now);
                }
                ApprovalState::Draft => {}
            }
        }
        Ok(version.clone())
    }

    fn get_use_case_draft(&self, use_case_id: i32) -> Result<Option<UseCaseDraft>, RepoError> {
        Ok(self
            .use_case_drafts
            .iter()
            .find(|d| d.use_case_id == use_case_id)
            .cloned())
    }

    fn list_use_case_drafts_by_project(
        &self,
        project_id: i32,
    ) -> Result<Vec<UseCaseDraft>, RepoError> {
        Ok(self
            .use_case_drafts
            .iter()
            .filter(|d| {
                self.use_cases
                    .iter()
                    .any(|u| u.id == d.use_case_id && u.project_id == project_id)
            })
            .cloned()
            .collect())
    }

    fn save_use_case_draft(
        &mut self,
        use_case_id: i32,
        base_revision: Option<i32>,
        base_version_id: Option<i32>,
        document: &serde_json::Value,
        user_id: i32,
    ) -> Result<Option<UseCaseDraft>, RepoError> {
        let now = chrono::Utc::now().naive_utc();
        let existing = self
            .use_case_drafts
            .iter_mut()
            .find(|d| d.use_case_id == use_case_id);
        match (existing, base_revision) {
            (None, None) => {
                let draft = UseCaseDraft {
                    use_case_id,
                    base_version_id,
                    document: document.clone(),
                    revision: 1,
                    updated_by: Some(user_id),
                    updated_at: now,
                };
                self.use_case_drafts.push(draft.clone());
                Ok(Some(draft))
            }
            (Some(draft), Some(revision)) if draft.revision == revision => {
                draft.document = document.clone();
                draft.revision += 1;
                draft.updated_by = Some(user_id);
                draft.updated_at = now;
                Ok(Some(draft.clone()))
            }
            _ => Ok(None),
        }
    }

    fn delete_use_case_draft(&mut self, use_case_id: i32) -> Result<bool, RepoError> {
        let before = self.use_case_drafts.len();
        self.use_case_drafts
            .retain(|d| d.use_case_id != use_case_id);
        Ok(self.use_case_drafts.len() < before)
    }

    fn publish_use_case_draft(
        &mut self,
        base_revision: i32,
        version: &NewUseCaseVersion,
    ) -> Result<Option<UseCaseVersion>, RepoError> {
        let Some(pos) = self
            .use_case_drafts
            .iter()
            .position(|d| d.use_case_id == version.use_case_id && d.revision == base_revision)
        else {
            return Ok(None);
        };
        self.use_case_drafts.remove(pos);
        let number = self
            .use_case_versions
            .iter()
            .filter(|v| v.use_case_id == version.use_case_id)
            .map(|v| v.version_number)
            .max()
            .unwrap_or(0)
            + 1;
        let id = self.next_use_case_id;
        self.next_use_case_id += 1;
        let now = chrono::Utc::now().naive_utc();
        let created = UseCaseVersion {
            id,
            use_case_id: version.use_case_id,
            version_number: number,
            document: version.document.clone(),
            title: version.title.clone(),
            primary_actor: version.primary_actor.clone(),
            approval_state: "draft".into(),
            reviewed_by: None,
            reviewed_at: None,
            approved_by: None,
            approved_at: None,
            change_note: version.change_note.clone(),
            created_by: Some(version.created_by),
            created_at: now,
        };
        self.use_case_versions.push(created.clone());
        if let Some(u) = self
            .use_cases
            .iter_mut()
            .find(|u| u.id == version.use_case_id)
        {
            u.current_version_id = Some(id);
            u.updated_at = now;
        }
        Ok(Some(created))
    }

    fn list_use_case_links(&self, use_case_id: i32) -> Result<Vec<UseCaseLink>, RepoError> {
        Ok(self
            .use_case_links
            .iter()
            .filter(|l| l.use_case_id == use_case_id)
            .cloned()
            .collect())
    }

    fn list_use_case_links_by_project(
        &self,
        project_id: i32,
    ) -> Result<Vec<UseCaseLink>, RepoError> {
        Ok(self
            .use_case_links
            .iter()
            .filter(|l| l.project_id == project_id)
            .cloned()
            .collect())
    }

    fn list_use_case_links_for_requirement(
        &self,
        requirement_id: i32,
    ) -> Result<Vec<UseCaseLink>, RepoError> {
        Ok(self
            .use_case_links
            .iter()
            .filter(|l| l.requirement_id == Some(requirement_id))
            .cloned()
            .collect())
    }

    fn list_use_case_links_for_verification(
        &self,
        verification_id: i32,
    ) -> Result<Vec<UseCaseLink>, RepoError> {
        Ok(self
            .use_case_links
            .iter()
            .filter(|l| l.verification_id == Some(verification_id))
            .cloned()
            .collect())
    }

    fn get_use_case_link(&self, id: i32) -> Result<UseCaseLink, RepoError> {
        self.use_case_links
            .iter()
            .find(|l| l.id == id)
            .cloned()
            .ok_or(RepoError::NotFound)
    }

    fn create_use_case_link(&mut self, new: &NewUseCaseLink) -> Result<UseCaseLink, RepoError> {
        if self.use_case_links.iter().any(|l| {
            l.use_case_id == new.use_case_id
                && l.element_id == new.element_id
                && l.requirement_id == new.requirement_id
                && l.verification_id == new.verification_id
        }) {
            return Err(RepoError::Duplicate("this link already exists".into()));
        }
        let id = self.next_use_case_id;
        self.next_use_case_id += 1;
        let link = UseCaseLink {
            id,
            project_id: new.project_id,
            use_case_id: new.use_case_id,
            element_id: new.element_id.clone(),
            requirement_id: new.requirement_id,
            verification_id: new.verification_id,
            linked_requirement_version_id: new.linked_requirement_version_id,
            rationale: new.rationale.clone(),
            suspect: false,
            suspect_at: None,
            suspect_reason: None,
            triggering_version_id: None,
            triggering_user_id: None,
            cleared_by: None,
            cleared_at: None,
            created_by: new.created_by,
            created_at: chrono::Utc::now().naive_utc(),
        };
        self.use_case_links.push(link.clone());
        Ok(link)
    }

    fn delete_use_case_link(&mut self, id: i32) -> Result<bool, RepoError> {
        let before = self.use_case_links.len();
        self.use_case_links.retain(|l| l.id != id);
        Ok(self.use_case_links.len() < before)
    }

    fn clear_use_case_link_suspect(
        &mut self,
        id: i32,
        user_id: i32,
        current_version_id: Option<i32>,
    ) -> Result<bool, RepoError> {
        let Some(link) = self
            .use_case_links
            .iter_mut()
            .find(|l| l.id == id && l.suspect)
        else {
            return Ok(false);
        };
        link.suspect = false;
        link.suspect_at = None;
        link.suspect_reason = None;
        link.cleared_by = Some(user_id);
        link.cleared_at = Some(chrono::Utc::now().naive_utc());
        link.linked_requirement_version_id = current_version_id;
        Ok(true)
    }

    fn delete_use_case_links_outside(
        &mut self,
        use_case_id: i32,
        keep: &[String],
    ) -> Result<Vec<UseCaseLink>, RepoError> {
        let (gone, kept): (Vec<UseCaseLink>, Vec<UseCaseLink>) =
            std::mem::take(&mut self.use_case_links)
                .into_iter()
                .partition(|l| {
                    l.use_case_id == use_case_id
                        && l.element_id.as_ref().is_some_and(|e| !keep.contains(e))
                });
        self.use_case_links = kept;
        Ok(gone)
    }

    fn list_use_case_comments(
        &self,
        use_case_id: i32,
        version_id: Option<i32>,
        element_id: Option<&str>,
    ) -> Result<Vec<UseCaseComment>, RepoError> {
        Ok(self
            .use_case_comments
            .iter()
            .filter(|c| c.use_case_id == use_case_id && c.deleted_at.is_none())
            .filter(|c| version_id.is_none_or(|v| c.use_case_version_id.is_none_or(|cv| cv == v)))
            .filter(|c| element_id.is_none_or(|e| c.element_id.as_deref() == Some(e)))
            .cloned()
            .collect())
    }

    fn create_use_case_comment(
        &mut self,
        new: &NewUseCaseComment,
    ) -> Result<UseCaseComment, RepoError> {
        let id = self.next_use_case_id;
        self.next_use_case_id += 1;
        let comment = UseCaseComment {
            id,
            use_case_id: new.use_case_id,
            use_case_version_id: new.use_case_version_id,
            element_id: new.element_id.clone(),
            author_id: new.author_id,
            body: new.body.clone(),
            created_at: chrono::Utc::now().naive_utc(),
            revision: None,
            updated_at: None,
            deleted_at: None,
        };
        self.use_case_comments.push(comment.clone());
        Ok(comment)
    }

    fn list_baseline_use_cases(&self, baseline_id: i32) -> Result<Vec<BaselineUseCase>, RepoError> {
        Ok(self
            .baseline_use_cases
            .iter()
            .filter(|b| b.baseline_id == baseline_id)
            .cloned()
            .collect())
    }

    fn list_baseline_use_case_links(
        &self,
        baseline_id: i32,
    ) -> Result<Vec<BaselineUseCaseLink>, RepoError> {
        Ok(self
            .baseline_use_case_links
            .iter()
            .filter(|b| b.baseline_id == baseline_id)
            .cloned()
            .collect())
    }

    fn use_case_in_baseline(&self, use_case_id: i32) -> Result<bool, RepoError> {
        Ok(self
            .baseline_use_cases
            .iter()
            .any(|b| b.use_case_id == use_case_id))
    }
}

impl super::ApprovalPolicyRepository for DieselRepoMock {
    fn get_approval_policy(&self, project_id: i32) -> Result<super::ApprovalPolicy, RepoError> {
        Ok(self
            .approval_policies
            .get(&project_id)
            .copied()
            .unwrap_or_default())
    }

    fn save_approval_policy(
        &mut self,
        project_id: i32,
        policy: super::ApprovalPolicy,
        _actor_id: i32,
    ) -> Result<(), RepoError> {
        self.approval_policies.insert(project_id, policy);
        Ok(())
    }

    fn get_requirement_version_authors(&self, version_id: i32) -> Result<Vec<i32>, RepoError> {
        let version = self.get_requirement_version_by_id(version_id)?;
        let saved_by = self.version_writers.get(&version_id).copied();
        Ok(std::iter::once(version.author_id).chain(saved_by).collect())
    }
}

impl super::RequirementWorkflowRepository for DieselRepoMock {
    fn get_requirement_workflow(
        &self,
        project_id: i32,
    ) -> Result<super::RequirementWorkflowRecord, RepoError> {
        Ok(self
            .requirement_workflows
            .get(&project_id)
            .cloned()
            .unwrap_or(super::RequirementWorkflowRecord {
                project_id,
                ..Default::default()
            }))
    }

    fn save_requirement_workflow(
        &mut self,
        project_id: i32,
        save: &super::RequirementWorkflowSave,
        actor_id: Option<i32>,
    ) -> Result<super::RequirementWorkflowRecord, RepoError> {
        let owned = |repo: &Self, id: i32| {
            repo.requirement_statuses
                .get(&id)
                .is_some_and(|s| s.project_id == project_id)
        };
        if save.remove_status_ids.iter().any(|id| !owned(self, *id))
            || save
                .states
                .iter()
                .filter_map(|s| s.status_id)
                .any(|id| !owned(self, id))
        {
            return Err(RepoError::CrossProjectViolation(
                "a workflow state belongs to another project".into(),
            ));
        }
        for id in &save.remove_status_ids {
            if self
                .requirement_versions
                .values()
                .any(|v| v.status_id == *id)
            {
                return Err(RepoError::BadInput(format!(
                    "status {id} is used by requirement versions and cannot be removed"
                )));
            }
        }
        let mut tags = std::collections::HashSet::new();
        for state in &save.states {
            if !tags.insert(state.tag.to_lowercase()) {
                return Err(RepoError::Duplicate(
                    "tag is already used in this project".into(),
                ));
            }
        }
        for id in &save.remove_status_ids {
            self.requirement_statuses.remove(id);
            self.statuses.remove(id);
        }
        let mut ids = HashMap::new();
        for state in &save.states {
            let id = state.status_id.unwrap_or_else(|| {
                self.requirement_statuses
                    .keys()
                    .max()
                    .map(|i| i + 1)
                    .unwrap_or(1)
            });
            let is_system = self
                .requirement_statuses
                .get(&id)
                .is_some_and(|s| s.is_system);
            let status = RequirementStatus {
                id,
                title: state.title.clone(),
                description: state.description.clone(),
                tag: state.tag.clone(),
                project_id,
                is_system,
                tag_color: state.tag_color.clone(),
            };
            self.requirement_statuses.insert(id, status.clone());
            self.statuses.insert(id, status);
            ids.insert(state.key.clone(), id);
        }
        let states = save
            .states
            .iter()
            .map(|state| RequirementWorkflowStateRow {
                status_id: ids[&state.key],
                project_id,
                approval_level: state.approval_level.clone(),
                is_initial: state.is_initial,
                is_final: state.is_final,
                requires_closed_out: state.requires_closed_out,
                position: state.position,
                canvas_x: state.canvas_x,
                canvas_y: state.canvas_y,
            })
            .collect();
        let mut transitions = Vec::new();
        for transition in &save.transitions {
            let (Some(from), Some(to)) =
                (ids.get(&transition.from_key), ids.get(&transition.to_key))
            else {
                return Err(RepoError::BadInput(
                    "a transition refers to an unknown state".into(),
                ));
            };
            transitions.push(RequirementWorkflowTransitionRow {
                id: self.next_workflow_transition_id,
                project_id,
                from_status_id: *from,
                to_status_id: *to,
                kind: transition.kind.clone(),
                label: transition.label.clone(),
                reviewers_only: transition.reviewers_only,
                requires_reason: transition.requires_reason,
                position: transition.position,
            });
            self.next_workflow_transition_id += 1;
        }
        let record = super::RequirementWorkflowRecord {
            project_id,
            enabled: save.enabled,
            updated_at: Some(epoch()),
            updated_by: actor_id,
            states,
            transitions,
        };
        self.requirement_workflows
            .insert(project_id, record.clone());
        Ok(record)
    }

    fn count_requirements_by_status(
        &self,
        project_id: i32,
    ) -> Result<HashMap<i32, i64>, RepoError> {
        let mut counts = HashMap::new();
        for requirement in self
            .requirements
            .values()
            .filter(|r| r.project_id == project_id)
        {
            *counts.entry(requirement.status_id).or_insert(0) += 1;
        }
        Ok(counts)
    }
}

#[cfg(test)]
mod log_filter_tests {
    use super::*;
    use crate::repository::{LogListQuery, LogRepository};

    #[test]
    fn get_logs_filtered_pages_and_filters_entity_type() {
        let mut repo = DieselRepoMock::default();
        for i in 0..3 {
            repo.insert_log(&NewLog {
                user_id: 1,
                entity_type: "requirement".into(),
                entity_id: Some(i),
                action_type: "create".into(),
                description: None,
                project_id: Some(1),
                old_values: None,
                new_values: None,
                ip_address: None,
                user_agent: None,
            })
            .unwrap();
        }
        repo.insert_log(&NewLog {
            user_id: 2,
            entity_type: "verification".into(),
            entity_id: Some(9),
            action_type: "update".into(),
            description: None,
            project_id: Some(2),
            old_values: None,
            new_values: None,
            ip_address: None,
            user_agent: None,
        })
        .unwrap();

        let (page, total) = repo
            .get_logs_filtered(&LogListQuery {
                entity_type: Some("requirement".into()),
                limit: 2,
                offset: 0,
                ..Default::default()
            })
            .unwrap();
        assert_eq!(total, 3);
        assert_eq!(page.len(), 2);
        assert!(page.iter().all(|l| l.entity_type == "requirement"));
    }
}
