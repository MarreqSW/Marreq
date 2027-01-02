// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Marreq

use diesel::prelude::*;
use serde_json::{Value, json};

use super::{idempotency::create_with_idempotency, map_db_error};
use crate::logger::{LogCtx, Logger, LoggerError};
use crate::models::catalog::{CatalogKind, CreateCatalogEntry, PatchCatalogEntry};
use crate::models::{Applicability, Category};
use crate::repository::errors::RepoError;
use crate::schema::{applicability, categories};

pub(crate) fn create_catalog_entry(
    conn: &mut PgConnection,
    kind: CatalogKind,
    project: i32,
    actor: &LogCtx,
    principal: &str,
    request: (&str, &[u8]),
    entry: &CreateCatalogEntry,
) -> Result<Value, RepoError> {
    macro_rules! create {
        ($table:ident, $row:ty, $operation:literal) => {
            create_with_idempotency(conn, actor.id(), principal, project, $operation, request, |conn| {
                use $table::dsl;
                let created = diesel::insert_into(dsl::$table)
                    .values((
                        dsl::project_id.eq(project),
                        dsl::tag.eq(&entry.tag),
                        dsl::title.eq(&entry.title),
                        dsl::description.eq(&entry.description),
                    ))
                    .get_result::<$row>(conn)
                    .map_err(map_db_error)?;
                Logger::created(conn, actor, created.id, &created).map_err(audit_error)?;
                Ok(json!({ "status": "ok", "id": created.id }))
            })
        };
    }
    match kind {
        CatalogKind::Category => create!(categories, Category, "create_category"),
        CatalogKind::Applicability => create!(applicability, Applicability, "create_applicability"),
    }
}

pub(crate) fn patch_catalog_entry(
    conn: &mut PgConnection,
    kind: CatalogKind,
    project: i32,
    id: i32,
    actor: &LogCtx,
    patch: &PatchCatalogEntry,
) -> Result<Value, RepoError> {
    macro_rules! update {
        ($table:ident, $row:ty) => {{
            use $table::dsl;
            conn.transaction(|conn| {
                let target = dsl::$table
                    .filter(dsl::project_id.eq(project))
                    .filter(dsl::id.eq(id));
                let before = target.for_update().get_result::<$row>(conn)?;
                // Avoid a redundant UPDATE and a duplicate audit event when the
                // requested fields already have their desired values.
                if patch.tag.as_ref().is_none_or(|tag| *tag == before.tag)
                    && patch
                        .title
                        .as_ref()
                        .is_none_or(|title| *title == before.title)
                    && patch
                        .description
                        .as_ref()
                        .is_none_or(|description| *description == before.description)
                {
                    return Ok(json!(before));
                }
                let after = diesel::update(target)
                    .set((
                        patch.tag.as_ref().map(|tag| dsl::tag.eq(tag)),
                        patch.title.as_ref().map(|title| dsl::title.eq(title)),
                        patch
                            .description
                            .as_ref()
                            .map(|description| dsl::description.eq(description)),
                    ))
                    .get_result::<$row>(conn)
                    .map_err(map_db_error)?;
                Logger::updated(conn, actor, &before, &after).map_err(audit_error)?;
                Ok(json!(after))
            })
        }};
    }
    match kind {
        CatalogKind::Category => update!(categories, Category),
        CatalogKind::Applicability => update!(applicability, Applicability),
    }
}

fn audit_error(error: LoggerError) -> RepoError {
    eprintln!("catalog audit failed: {error:?}");
    RepoError::Db(diesel::result::Error::RollbackTransaction)
}
