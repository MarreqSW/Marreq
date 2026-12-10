// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Marreq

use chrono::NaiveDateTime;
use diesel::QueryableByName;
use diesel::sql_types::{Integer, Nullable, Text, Timestamp};
use serde::Serialize;

use super::RepoError;
use crate::auth::guards::{ApiUserOrBearer, AuthenticationSource};
use crate::models::{EntityType, NewLog, NewNotification};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum DiscussionKind {
    Requirement,
    UseCase,
}

impl DiscussionKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Requirement => "requirement",
            Self::UseCase => "use_case",
        }
    }

    pub(crate) fn scope(self, write: bool) -> &'static str {
        match (self, write) {
            (Self::Requirement, false) => "requirements:read",
            (Self::Requirement, true) => "requirements:write",
            (Self::UseCase, false) => "use_cases:read",
            (Self::UseCase, true) => "use_cases:write",
        }
    }

    pub fn validate_body(self, body: &str) -> Result<&str, RepoError> {
        let body = body.trim();
        if body.is_empty() {
            return Err(RepoError::BadInput("comment body must not be empty".into()));
        }
        if matches!(self, Self::UseCase) && body.chars().count() > 10_000 {
            return Err(RepoError::BadInput(
                "comment body must be at most 10000 characters".into(),
            ));
        }
        Ok(body)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct DiscussionTarget {
    pub kind: DiscussionKind,
    pub project_id: i32,
    pub parent_id: i32,
    pub comment_id: i32,
}

pub struct DiscussionActor {
    pub user_id: i32,
    pub source: AuthenticationSource,
    pub ip_address: Option<String>,
    pub user_agent: Option<String>,
}

impl From<&ApiUserOrBearer> for DiscussionActor {
    fn from(auth: &ApiUserOrBearer) -> Self {
        Self {
            user_id: auth.user().id,
            source: auth.source().clone(),
            ip_address: auth.log_ctx().ip_address().map(str::to_owned),
            user_agent: auth.log_ctx().user_agent().map(str::to_owned),
        }
    }
}

pub enum CommentChange<'a> {
    Edit(&'a str),
    Delete,
}

#[derive(Clone, Debug, Serialize)]
pub struct CommentMutation {
    pub revision: i32,
    pub body: String,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Clone, Debug, QueryableByName, Serialize)]
pub struct CommentRevision {
    #[diesel(sql_type = Integer)]
    pub revision: i32,
    #[diesel(sql_type = Nullable<Text>)]
    pub body: Option<String>,
    #[diesel(sql_type = Integer)]
    pub actor_id: i32,
    #[diesel(sql_type = Timestamp)]
    pub recorded_at: NaiveDateTime,
    #[diesel(sql_type = Nullable<Integer>)]
    pub version_id: Option<i32>,
    #[diesel(sql_type = Nullable<Text>)]
    pub element_id: Option<String>,
    #[diesel(sql_type = Text)]
    pub operation: String,
}

pub trait DiscussionRepository {
    fn mutate_comment(
        &mut self,
        actor: &DiscussionActor,
        target: DiscussionTarget,
        expected_revision: i32,
        change: CommentChange<'_>,
    ) -> Result<(CommentMutation, Vec<NewNotification>), RepoError>;

    fn comment_history(
        &self,
        actor: &DiscussionActor,
        target: DiscussionTarget,
    ) -> Result<Vec<CommentRevision>, RepoError>;
}

pub(super) fn check_revision(revision: i32, deleted: bool, expected: i32) -> Result<(), RepoError> {
    if expected <= 0 {
        return Err(RepoError::BadInput(
            "expected_revision must be positive".into(),
        ));
    }
    if deleted {
        return Err(RepoError::Conflict("comment has been deleted".into()));
    }
    if revision != expected {
        return Err(RepoError::Conflict("comment revision has changed".into()));
    }
    Ok(())
}

pub(super) fn mutation_log(
    actor: &DiscussionActor,
    target: DiscussionTarget,
    previous: i32,
    version_id: Option<i32>,
    element_id: Option<&str>,
    deleting: bool,
) -> NewLog {
    let principal = match &actor.source {
        AuthenticationSource::Session => serde_json::json!({"type": "session"}),
        AuthenticationSource::ApiToken { .. } => serde_json::json!({"type": "api_token"}),
        AuthenticationSource::DelegatedOAuth {
            grant_id,
            client_id,
            ..
        } => {
            serde_json::json!({"type": "delegated_oauth", "grant_id": grant_id, "client_id": client_id})
        }
    };
    NewLog {
        user_id: actor.user_id,
        action_type: if deleting { "DELETE" } else { "UPDATE" }.into(),
        entity_type: EntityType::Comment.to_string(),
        entity_id: Some(target.comment_id),
        project_id: Some(target.project_id),
        old_values: Some(serde_json::json!({"revision": previous}).to_string()),
        new_values: Some(
            serde_json::json!({
                "revision": previous + 1,
                "discussion_kind": target.kind.as_str(),
                "parent_id": target.parent_id,
                "version_id": version_id,
                "element_id": element_id,
                "principal": principal
            })
            .to_string(),
        ),
        description: Some(format!(
            "{} comment on {} {}",
            if deleting { "Deleted" } else { "Edited" },
            target.kind.as_str(),
            target.parent_id
        )),
        ip_address: actor.ip_address.clone(),
        user_agent: actor.user_agent.clone(),
    }
}
