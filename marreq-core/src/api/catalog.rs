use crate::api::prelude::*;
use crate::auth::guards::ProjectRequirementsRead;
use crate::repository::{CustomFieldRepository, LookupRepository};

#[get("/projects/<project_id>/catalog")]
pub fn get(
    access: ProjectRequirementsRead,
    project_id: i32,
    state: &State<AppState>,
) -> ApiResult<Json<Value>> {
    require_project_permission(
        state,
        access.user(),
        project_id,
        Permission::ViewRequirements,
    )?;
    let repo = state.repo_read();
    Ok(Json(json!({
        "categories": repo.get_categories_by_project(project_id)?,
        "applicability": repo.get_applicability_by_project(project_id)?,
        "requirement_statuses": repo.get_requirement_status_by_project(project_id)?,
        "verification_statuses": repo.get_verification_status_by_project(project_id)?,
        "verification_methods": repo.get_verification_methods_by_project(project_id)?,
        "custom_fields": repo.list_custom_field_definitions_by_project(project_id)?,
    })))
}

pub(super) fn catalog_service<'a>(
    state: &'a State<AppState>,
    access: &'a crate::auth::guards::ProjectConfigurationWrite,
    project: i32,
) -> crate::services::catalog_service::CatalogService<'a> {
    crate::services::catalog_service::CatalogService {
        state: state.inner(),
        project,
        user: access.user(),
        actor: access.log_ctx(),
    }
}

pub(super) fn required_catalog_key(
    key: &crate::api::idempotency::OptionalIdempotencyKey,
) -> ApiResult<&str> {
    key.0
        .as_deref()
        .ok_or_else(|| ApiError::BadRequest("Idempotency-Key is required".into()))
}

pub(super) fn catalog_mutation_error(error: crate::repository::errors::RepoError) -> ApiError {
    use crate::repository::errors::RepoError;
    use diesel::result::{DatabaseErrorKind, Error};
    match error {
        RepoError::Db(Error::DatabaseError(DatabaseErrorKind::ForeignKeyViolation, _)) => {
            ApiError::NotFound("record not found".into())
        }
        RepoError::Db(Error::NotFound) => ApiError::NotFound("record not found".into()),
        RepoError::Db(_) | RepoError::Pool(_) => {
            ApiError::Internal("catalog mutation failed".into())
        }
        other => other.into(),
    }
}
