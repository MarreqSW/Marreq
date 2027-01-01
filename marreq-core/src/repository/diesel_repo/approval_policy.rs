// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Marreq

//! Per-project approval rules.

use super::DieselRepo;
use crate::repository::errors::RepoError;
use crate::repository::{ApprovalPolicy, ApprovalPolicyRepository};
use crate::schema::{project_approval_policies, requirement_versions};
use diesel::prelude::*;

impl ApprovalPolicyRepository for DieselRepo {
    fn get_approval_policy(&self, project_id: i32) -> Result<ApprovalPolicy, RepoError> {
        let mut conn = self.get_conn()?;
        let author_cannot_approve = project_approval_policies::table
            .find(project_id)
            .select(project_approval_policies::author_cannot_approve)
            .first(conn.as_mut())
            .optional()?
            .unwrap_or(false);
        Ok(ApprovalPolicy {
            author_cannot_approve,
        })
    }

    fn save_approval_policy(
        &mut self,
        project_id: i32,
        policy: ApprovalPolicy,
        actor_id: i32,
    ) -> Result<(), RepoError> {
        use project_approval_policies::dsl;
        let mut conn = self.get_conn()?;
        let values = (
            dsl::author_cannot_approve.eq(policy.author_cannot_approve),
            dsl::updated_at.eq(chrono::Utc::now().naive_utc()),
            dsl::updated_by.eq(Some(actor_id)),
        );
        diesel::insert_into(dsl::project_approval_policies)
            .values((dsl::project_id.eq(project_id), values))
            .on_conflict(dsl::project_id)
            .do_update()
            .set(values)
            .execute(conn.as_mut())?;
        Ok(())
    }

    fn get_requirement_version_authors(&self, version_id: i32) -> Result<Vec<i32>, RepoError> {
        let mut conn = self.get_conn()?;
        let found: Option<(Option<i32>, i32)> = requirement_versions::table
            .find(version_id)
            .select((
                requirement_versions::created_by,
                requirement_versions::author_id,
            ))
            .first(conn.as_mut())
            .optional()?;
        let (created_by, author_id) = found.ok_or(RepoError::NotFound)?;
        Ok(std::iter::once(author_id).chain(created_by).collect())
    }
}
