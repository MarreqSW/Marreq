// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Marreq

use serde_json::Value;

use crate::app::AppState;
use crate::authorization::require_project_permission_for_service;
use crate::logger::LogCtx;
use crate::models::User;
use crate::models::catalog::{CatalogKind, CreateCatalogEntry, PatchCatalogEntry};
use crate::permissions::Permission;
use crate::repository::cache::Cache;
use crate::repository::diesel_repo::{create_catalog_entry, patch_catalog_entry};
use crate::repository::errors::RepoError;
use crate::validation::validate_catalog_fields;

/// Catalog mutations through the project-scoped API. Legacy session APIs
/// continue to use CategoryService and ApplicabilityService.
pub(crate) struct CatalogService<'a> {
    pub state: &'a AppState,
    pub project: i32,
    pub user: &'a User,
    pub actor: &'a LogCtx,
}

impl CatalogService<'_> {
    pub fn create(
        &self,
        kind: CatalogKind,
        principal: &str,
        key: &str,
        mut entry: CreateCatalogEntry,
    ) -> Result<Value, RepoError> {
        let repo = self.state.try_repo_write()?;
        self.require_manage(&repo)?;
        // Fingerprint the submitted fields before canonicalizing whitespace.
        let payload = serde_json::to_vec(&entry)
            .map_err(|_| RepoError::BadInput("invalid catalog payload".into()))?;
        for field in [&mut entry.title, &mut entry.description, &mut entry.tag] {
            *field = field.trim().to_owned();
        }
        validate_catalog_fields(
            Some(&entry.title),
            Some(&entry.description),
            Some(&entry.tag),
        )
        .map_err(|error| RepoError::BadInput(error.to_string()))?;
        let mut conn = repo.inner_repo().get_conn()?;
        let response = create_catalog_entry(
            conn.as_mut(),
            kind,
            self.project,
            self.actor,
            principal,
            (key, &payload),
            &entry,
        )?;
        let id = serde_json::from_value::<i32>(response["id"].clone()).map_err(|_| {
            RepoError::Db(diesel::result::Error::DeserializationError(
                "invalid stored catalog identifier".into(),
            ))
        })?;
        self.invalidate(&repo.cache(), kind, id);
        Ok(response)
    }

    pub fn patch(
        &self,
        kind: CatalogKind,
        id: i32,
        mut patch: PatchCatalogEntry,
    ) -> Result<Value, RepoError> {
        let repo = self.state.try_repo_write()?;
        self.require_manage(&repo)?;
        if id <= 0 {
            return Err(RepoError::BadInput(
                "catalog entry id must be positive".into(),
            ));
        }
        if patch.title.is_none() && patch.description.is_none() && patch.tag.is_none() {
            return Err(RepoError::BadInput(
                "at least one catalog field is required".into(),
            ));
        }
        for field in [&mut patch.title, &mut patch.description, &mut patch.tag]
            .into_iter()
            .flatten()
        {
            *field = field.trim().to_owned();
        }
        validate_catalog_fields(
            patch.title.as_deref(),
            patch.description.as_deref(),
            patch.tag.as_deref(),
        )
        .map_err(|error| RepoError::BadInput(error.to_string()))?;
        let mut conn = repo.inner_repo().get_conn()?;
        let response =
            patch_catalog_entry(conn.as_mut(), kind, self.project, id, self.actor, &patch)?;
        self.invalidate(&repo.cache(), kind, id);
        Ok(response)
    }

    fn require_manage(&self, repo: &crate::app::DieselCachedRepo) -> Result<(), RepoError> {
        require_project_permission_for_service(
            repo,
            self.user,
            self.project,
            Permission::ManageProjectConfiguration,
        )
    }

    fn invalidate(&self, cache: &Cache, kind: CatalogKind, id: i32) {
        match kind {
            CatalogKind::Category => cache.invalidate_category(id),
            CatalogKind::Applicability => cache.invalidate_applicability(id),
        }
        cache.invalidate_project(self.project);
    }
}
