// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Marreq

use rocket::Request;
use rocket::http::Status;
use rocket::response::{Responder, Response};
use rocket::serde::json::json;

use diesel::result::{DatabaseErrorKind, Error as DieselError};

use crate::repository::errors::RepoError;
use crate::validation::ValidationError;

pub type ApiResult<T> = Result<T, ApiError>;

#[derive(Debug)]
pub enum ApiError {
    BadRequest(String),
    Unauthorized(String),
    NotFound(String),
    Forbidden(String),
    Conflict(String),
    /// Returned when a row would cross a project boundary (HTTP 422).
    UnprocessableEntity(String),
    /// Returned when a route is intentionally unavailable in the current
    /// deployment mode (e.g. admin user creation in Cloud mode).
    Gone(String),
    /// Upload over the per-file limit or the project's storage quota (HTTP 413).
    PayloadTooLarge(String),
    /// Upload whose file type is not on the allowlist (HTTP 415).
    UnsupportedMediaType(String),
    /// The caller exceeded a rate limit (HTTP 429).
    TooManyRequests(String),
    Internal(String),
}

impl ApiError {
    pub fn message(&self) -> &str {
        match self {
            ApiError::BadRequest(msg)
            | ApiError::Unauthorized(msg)
            | ApiError::NotFound(msg)
            | ApiError::Forbidden(msg)
            | ApiError::Conflict(msg)
            | ApiError::UnprocessableEntity(msg)
            | ApiError::Gone(msg)
            | ApiError::PayloadTooLarge(msg)
            | ApiError::UnsupportedMediaType(msg)
            | ApiError::TooManyRequests(msg)
            | ApiError::Internal(msg) => msg,
        }
    }

    pub fn status(&self) -> Status {
        match self {
            ApiError::BadRequest(_) => Status::BadRequest,
            ApiError::Unauthorized(_) => Status::Unauthorized,
            ApiError::NotFound(_) => Status::NotFound,
            ApiError::Forbidden(_) => Status::Forbidden,
            ApiError::Conflict(_) => Status::Conflict,
            ApiError::UnprocessableEntity(_) => Status::UnprocessableEntity,
            ApiError::Gone(_) => Status::Gone,
            ApiError::PayloadTooLarge(_) => Status::PayloadTooLarge,
            ApiError::UnsupportedMediaType(_) => Status::UnsupportedMediaType,
            ApiError::TooManyRequests(_) => Status::TooManyRequests,
            ApiError::Internal(_) => Status::InternalServerError,
        }
    }
}

impl<'r> Responder<'r, 'static> for ApiError {
    fn respond_to(self, req: &'r Request<'_>) -> rocket::response::Result<'static> {
        let status = self.status();
        Response::build_from(
            json!({
                "status": status.code,
                "error": status.reason_lossy(),
                "message": self.message(),
            })
            .respond_to(req)?,
        )
        .status(status)
        .ok()
    }
}

impl From<RepoError> for ApiError {
    fn from(value: RepoError) -> Self {
        match value {
            RepoError::NotFound => ApiError::NotFound("record not found".into()),
            RepoError::Db(DieselError::DatabaseError(
                DatabaseErrorKind::UniqueViolation
                | DatabaseErrorKind::ForeignKeyViolation
                | DatabaseErrorKind::CheckViolation
                | DatabaseErrorKind::NotNullViolation,
                info,
            )) => ApiError::BadRequest(info.message().to_string()),
            RepoError::Db(DieselError::NotFound) => ApiError::NotFound("record not found".into()),
            RepoError::Db(_) => ApiError::Internal("database query failed".into()),
            RepoError::Pool(err) => ApiError::Internal(format!("connection pool error: {}", err)),
            RepoError::BadInput(msg) => ApiError::BadRequest(msg),
            RepoError::Unauthorized => ApiError::Forbidden("operation not permitted".into()),
            RepoError::Duplicate(msg) | RepoError::Conflict(msg) => ApiError::Conflict(msg),
            RepoError::CrossProjectViolation(msg) => ApiError::UnprocessableEntity(msg),
            RepoError::Archived => {
                ApiError::Forbidden(crate::repository::errors::ARCHIVED_MESSAGE.into())
            }
        }
    }
}

impl From<crate::authorization::AuthorizationError> for ApiError {
    fn from(value: crate::authorization::AuthorizationError) -> Self {
        match value {
            crate::authorization::AuthorizationError::Forbidden => {
                ApiError::Forbidden("permission denied".into())
            }
            crate::authorization::AuthorizationError::Archived => {
                ApiError::Forbidden(crate::repository::errors::ARCHIVED_MESSAGE.into())
            }
            crate::authorization::AuthorizationError::Repository(error) => error.into(),
        }
    }
}

impl From<Box<dyn std::error::Error>> for ApiError {
    fn from(value: Box<dyn std::error::Error>) -> Self {
        ApiError::Internal(value.to_string())
    }
}

impl From<ValidationError> for ApiError {
    fn from(value: ValidationError) -> Self {
        ApiError::BadRequest(value.to_string())
    }
}

impl From<serde_json::Error> for ApiError {
    fn from(value: serde_json::Error) -> Self {
        ApiError::Internal(format!("serialization failed: {value}"))
    }
}

impl From<crate::services::requirement_workflow_service::WorkflowError> for ApiError {
    fn from(value: crate::services::requirement_workflow_service::WorkflowError) -> Self {
        use crate::services::requirement_workflow_service::WorkflowError;
        match value {
            WorkflowError::Repo(error) => error.into(),
            WorkflowError::Forbidden(message) => ApiError::Forbidden(message),
            other @ (WorkflowError::Rule(_) | WorkflowError::Invalid(_)) => {
                ApiError::UnprocessableEntity(other.to_string())
            }
        }
    }
}
