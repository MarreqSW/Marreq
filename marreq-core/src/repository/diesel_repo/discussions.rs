// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Marreq

use chrono::{NaiveDateTime, Utc};
use diesel::prelude::*;
use diesel::sql_types::{Integer, Nullable, Text, Timestamp};

use super::DieselRepo;
use crate::auth::guards::AuthenticationSource;
use crate::models::NewNotification;
use crate::permissions::{Permission, project_role_allows};
use crate::repository::{RepoError, discussions::*};
use crate::schema::{
    discussion_comment_revisions, logs, notifications, oauth_access_tokens, oauth_grants,
    project_members, projects, user_api_tokens, users,
};
use crate::services::mentions::extract_mentions;

/// All SQL identifiers come from the discussion model. Request data is bound.
struct DiscussionTables {
    parent: &'static str,
    comment: &'static str,
    version: &'static str,
    parent_id: &'static str,
    version_id: &'static str,
    element: &'static str,
}

impl From<DiscussionKind> for DiscussionTables {
    fn from(kind: DiscussionKind) -> Self {
        match kind {
            DiscussionKind::Requirement => Self {
                parent: "requirements",
                comment: "requirement_comments",
                version: "requirement_versions",
                parent_id: "requirement_id",
                version_id: "requirement_version_id",
                element: "NULL::text",
            },
            DiscussionKind::UseCase => Self {
                parent: "use_cases",
                comment: "use_case_comments",
                version: "use_case_versions",
                parent_id: "use_case_id",
                version_id: "use_case_version_id",
                element: "c.element_id::text",
            },
        }
    }
}

#[derive(QueryableByName)]
struct StoredComment {
    #[diesel(sql_type = Integer)]
    author_id: i32,
    #[diesel(sql_type = Integer)]
    revision: i32,
    #[diesel(sql_type = Text)]
    body: String,
    #[diesel(sql_type = Nullable<Timestamp>)]
    updated_at: Option<NaiveDateTime>,
    #[diesel(sql_type = Nullable<Timestamp>)]
    deleted_at: Option<NaiveDateTime>,
    #[diesel(sql_type = Timestamp)]
    recorded_at: NaiveDateTime,
    #[diesel(sql_type = Integer)]
    actor_id: i32,
    #[diesel(sql_type = Nullable<Integer>)]
    version_id: Option<i32>,
    #[diesel(sql_type = Nullable<Text>)]
    element_id: Option<String>,
}

impl DiscussionTables {
    fn load(
        &self,
        conn: &mut PgConnection,
        target: DiscussionTarget,
        write: bool,
    ) -> Result<StoredComment, RepoError> {
        let lock = if write { "UPDATE" } else { "SHARE" };
        let row = diesel::sql_query(format!(
            "SELECT c.author_id, COALESCE(c.revision, 1) AS revision, c.body, c.updated_at, c.deleted_at,
                COALESCE(c.deleted_at, c.updated_at, c.created_at) AS recorded_at,
                COALESCE(c.deleted_by, c.updated_by, c.author_id) AS actor_id,
                c.{version_id} AS version_id, {element} AS element_id
             FROM {comment} c JOIN {parent} p ON p.id = c.{parent_id}
             WHERE c.id = $1 AND p.id = $2 AND p.project_id = $3
             FOR SHARE OF p FOR {lock} OF c",
            version_id = self.version_id,
            element = self.element,
            comment = self.comment,
            parent = self.parent,
            parent_id = self.parent_id,
        ))
        .bind::<Integer, _>(target.comment_id)
        .bind::<Integer, _>(target.parent_id)
        .bind::<Integer, _>(target.project_id)
        .get_result::<StoredComment>(conn)?;
        Ok(row)
    }

    fn check_version(
        &self,
        conn: &mut PgConnection,
        target: DiscussionTarget,
        version_id: Option<i32>,
    ) -> Result<(), RepoError> {
        let Some(version_id) = version_id else {
            return Ok(());
        };
        #[derive(QueryableByName)]
        struct VersionState {
            #[diesel(sql_type = Text)]
            approval_state: String,
        }
        let version = diesel::sql_query(format!(
            "SELECT approval_state::text AS approval_state FROM {} WHERE id = $1 AND {} = $2 FOR SHARE",
            self.version, self.parent_id,
        ))
        .bind::<Integer, _>(version_id)
        .bind::<Integer, _>(target.parent_id)
        .get_result::<VersionState>(conn)?;
        if crate::config::lock_approved_version_comments()
            && version.approval_state.eq_ignore_ascii_case("approved")
        {
            return Err(RepoError::Unauthorized);
        }
        Ok(())
    }
}

struct LockedPermissions {
    is_admin: bool,
    role: Option<i32>,
}

impl LockedPermissions {
    fn allows(&self, permission: Permission) -> bool {
        project_role_allows(self.is_admin, self.role, permission)
    }
}

fn lock_permissions(
    conn: &mut PgConnection,
    actor: &DiscussionActor,
    target: DiscussionTarget,
    write: bool,
) -> Result<LockedPermissions, RepoError> {
    let archived = projects::table
        .find(target.project_id)
        .select(projects::archived_at)
        .for_share()
        .first::<Option<NaiveDateTime>>(conn)?;
    if write && archived.is_some() {
        return Err(RepoError::Archived);
    }
    let is_admin = users::table
        .find(actor.user_id)
        .select(users::is_admin)
        .for_share()
        .first(conn)?;
    let role = project_members::table
        .find((target.project_id, actor.user_id))
        .select(project_members::role)
        .for_share()
        .first(conn)
        .optional()?;
    let authenticated = match &actor.source {
        AuthenticationSource::Session => true,
        AuthenticationSource::ApiToken { token_hash, .. } => user_api_tokens::table
            .filter(user_api_tokens::token_hash.eq(token_hash))
            .filter(user_api_tokens::user_id.eq(actor.user_id))
            .filter(
                user_api_tokens::project_id
                    .is_null()
                    .or(user_api_tokens::project_id.eq(target.project_id)),
            )
            .select(user_api_tokens::id)
            .for_share()
            .first::<i32>(conn)
            .optional()?
            .is_some(),
        AuthenticationSource::DelegatedOAuth {
            grant_id,
            access_hash,
            ..
        } => {
            let grant = oauth_grants::table
                .find(grant_id)
                .filter(oauth_grants::user_id.eq(actor.user_id))
                .filter(oauth_grants::revoked_at.is_null())
                .select(oauth_grants::scopes)
                .for_share()
                .first::<Vec<String>>(conn)
                .optional()?;
            let access = oauth_access_tokens::table
                .find(access_hash)
                .filter(oauth_access_tokens::grant_id.eq(grant_id))
                .filter(oauth_access_tokens::expires_at.gt(Utc::now().naive_utc()))
                .select(oauth_access_tokens::scopes)
                .for_share()
                .first::<Vec<String>>(conn)
                .optional()?;
            let scope = target.kind.scope(write);
            grant.zip(access).is_some_and(|(grant, access)| {
                grant.iter().any(|held| held == scope) && access.iter().any(|held| held == scope)
            })
        }
    };
    if !authenticated {
        return Err(RepoError::Unauthorized);
    }
    Ok(LockedPermissions { is_admin, role })
}

fn insert_new_mentions(
    conn: &mut PgConnection,
    target: DiscussionTarget,
    actor_id: i32,
    old_body: &str,
    body: &str,
) -> Result<Vec<NewNotification>, RepoError> {
    let previous = extract_mentions(old_body);
    let mentions: Vec<_> = extract_mentions(body)
        .into_iter()
        .filter(|name| !previous.contains(name))
        .collect();
    if mentions.is_empty() {
        return Ok(Vec::new());
    }

    let members = project_members::table
        .inner_join(users::table)
        .filter(project_members::project_id.eq(target.project_id))
        .filter(project_members::user_id.ne(actor_id))
        .select((
            users::id,
            users::username,
            users::is_admin,
            project_members::role,
        ))
        .for_share()
        .load::<(i32, String, bool, i32)>(conn)?;
    let notices: Vec<_> = members
        .into_iter()
        .filter(|(_, username, is_admin, role)| {
            project_role_allows(*is_admin, Some(*role), Permission::ViewRequirements)
                && mentions
                    .iter()
                    .any(|name| name.eq_ignore_ascii_case(username))
        })
        .map(|(user_id, _, _, _)| NewNotification {
            user_id,
            project_id: Some(target.project_id),
            notification_type: "mentioned".into(),
            title: "You were mentioned in a discussion".into(),
            body: None,
            entity_type: Some(target.kind.as_str().into()),
            entity_id: Some(target.parent_id),
            actor_id: Some(actor_id),
        })
        .collect();
    for notice in &notices {
        diesel::insert_into(notifications::table)
            .values(notice)
            .execute(conn)?;
    }
    Ok(notices)
}

/// Old notices did not record a comment ID, so clear all discussion excerpts
/// for this parent. Ordinary readers also suppress excerpts before this cleanup.
fn scrub_legacy_copies(conn: &mut PgConnection, target: DiscussionTarget) -> Result<(), RepoError> {
    use notifications::dsl as notice;
    diesel::update(
        notice::notifications
            .filter(notice::project_id.eq(target.project_id))
            .filter(notice::entity_type.eq(target.kind.as_str()))
            .filter(notice::entity_id.eq(target.parent_id))
            .filter(notice::notification_type.eq_any(["comment_added", "mentioned"]))
            .filter(notice::body.is_not_null()),
    )
    .set(notice::body.eq(None::<String>))
    .execute(conn)?;

    let (operation, key) = match target.kind {
        DiscussionKind::Requirement => (
            "create_requirement_comment",
            format!(
                "project:{}:requirement:{}",
                target.project_id, target.parent_id
            ),
        ),
        DiscussionKind::UseCase => (
            "create_use_case_comment",
            format!(
                "project:{}:use_case:{}:comments",
                target.project_id, target.parent_id
            ),
        ),
    };
    diesel::sql_query(
        "UPDATE mcp_idempotency SET response_json = jsonb_build_object('id', $3)
            WHERE operation = $1 AND target_key = $2 AND response_json->'id' = to_jsonb($3::integer)
            AND response_json ? 'body'",
    )
    .bind::<Text, _>(operation)
    .bind::<Text, _>(key)
    .bind::<Integer, _>(target.comment_id)
    .execute(conn)?;
    Ok(())
}

impl DiscussionRepository for DieselRepo {
    fn mutate_comment(
        &mut self,
        actor: &DiscussionActor,
        target: DiscussionTarget,
        expected_revision: i32,
        change: CommentChange<'_>,
    ) -> Result<(CommentMutation, Vec<NewNotification>), RepoError> {
        let deleting = matches!(change, CommentChange::Delete);
        let mut conn = self.get_conn()?;
        conn.as_mut().transaction(|conn| {
            let permissions = lock_permissions(conn, actor, target, true)?;
            if !permissions.allows(Permission::EditRequirements) {
                return Err(RepoError::Unauthorized);
            }
            let tables = DiscussionTables::from(target.kind);
            let current = tables.load(conn, target, true)?;
            if actor.user_id != current.author_id
                && !(deleting && permissions.allows(Permission::ModerateComments))
            {
                return Err(RepoError::Unauthorized);
            }
            tables.check_version(conn, target, current.version_id)?;
            check_revision(
                current.revision,
                current.deleted_at.is_some(),
                expected_revision,
            )?;
            let body = match change {
                CommentChange::Edit(body) => target.kind.validate_body(body)?,
                CommentChange::Delete => "",
            };
            if !deleting && body == current.body {
                return Ok((
                    CommentMutation {
                        revision: current.revision,
                        body: current.body,
                        updated_at: current.updated_at,
                    },
                    Vec::new(),
                ));
            }

            use discussion_comment_revisions::dsl as history;
            diesel::insert_into(history::discussion_comment_revisions)
                .values((
                    history::discussion_kind.eq(target.kind.as_str()),
                    history::comment_id.eq(target.comment_id),
                    history::revision.eq(current.revision),
                    history::project_id.eq(target.project_id),
                    history::parent_id.eq(target.parent_id),
                    history::version_id.eq(current.version_id),
                    history::element_id.eq(current.element_id.as_deref()),
                    history::body.eq(&current.body),
                    history::actor_id.eq(current.actor_id),
                    history::recorded_at.eq(current.recorded_at),
                ))
                .execute(conn)?;

            let now = Utc::now().naive_utc();
            let timestamp = if deleting { "deleted_at" } else { "updated_at" };
            let actor_column = if deleting { "deleted_by" } else { "updated_by" };
            let rows = diesel::sql_query(format!(
                "UPDATE {} SET body = $1, {timestamp} = $2, {actor_column} = $3,
                    revision = $5 + 1 WHERE id = $4 AND COALESCE(revision, 1) = $5",
                tables.comment,
            ))
            .bind::<Text, _>(body)
            .bind::<Timestamp, _>(now)
            .bind::<Integer, _>(actor.user_id)
            .bind::<Integer, _>(target.comment_id)
            .bind::<Integer, _>(expected_revision)
            .execute(conn)?;
            if rows != 1 {
                return Err(RepoError::Conflict("comment revision has changed".into()));
            }

            let audit = mutation_log(
                actor,
                target,
                current.revision,
                current.version_id,
                current.element_id.as_deref(),
                deleting,
            );
            diesel::insert_into(logs::table)
                .values((audit, logs::created_at.eq(now)))
                .execute(conn)?;
            scrub_legacy_copies(conn, target)?;
            let notices = insert_new_mentions(conn, target, actor.user_id, &current.body, body)?;
            Ok((
                CommentMutation {
                    revision: current.revision + 1,
                    body: body.into(),
                    updated_at: if deleting {
                        current.updated_at
                    } else {
                        Some(now)
                    },
                },
                notices,
            ))
        })
    }

    fn comment_history(
        &self,
        actor: &DiscussionActor,
        target: DiscussionTarget,
    ) -> Result<Vec<CommentRevision>, RepoError> {
        let mut conn = self.get_conn()?;
        conn.as_mut().transaction(|conn| {
            let permissions = lock_permissions(conn, actor, target, false)?;
            if !permissions.allows(Permission::ViewCommentHistory) {
                return Err(RepoError::Unauthorized);
            }
            let current = DiscussionTables::from(target.kind).load(conn, target, false)?;
            let mut revisions: Vec<CommentRevision> = diesel::sql_query(
                "SELECT revision, body, actor_id, recorded_at, version_id, element_id,
                    CASE WHEN revision = 1 THEN 'created' ELSE 'edited' END AS operation
                 FROM discussion_comment_revisions WHERE discussion_kind = $1 AND comment_id = $2
                    AND project_id = $3 AND parent_id = $4 ORDER BY revision",
            )
            .bind::<Text, _>(target.kind.as_str())
            .bind::<Integer, _>(target.comment_id)
            .bind::<Integer, _>(target.project_id)
            .bind::<Integer, _>(target.parent_id)
            .load(conn)?;
            revisions.push(CommentRevision {
                revision: current.revision,
                body: current.deleted_at.is_none().then_some(current.body),
                actor_id: current.actor_id,
                recorded_at: current.recorded_at,
                version_id: current.version_id,
                element_id: current.element_id,
                operation: if current.deleted_at.is_some() {
                    "deleted"
                } else if current.revision == 1 {
                    "created"
                } else {
                    "edited"
                }
                .into(),
            });
            Ok(revisions)
        })
    }
}
