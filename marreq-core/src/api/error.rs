// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Marreq

use rocket::Request;
use rocket::http::Status;
use rocket::response::{Responder, Response};
use rocket::serde::json::json;

use diesel::result::Error as DieselError;

use crate::repository::errors::{RepoError, constraint_message};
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
    /// A failure of the server (HTTP 500). The text is for the server log; the
    /// client gets [`INTERNAL_MESSAGE`].
    Internal(String),
    /// A failure of the server whose message helps the person who reads it
    /// (HTTP 500). It is shown as is: never put the text of a database,
    /// provider or file system error in it, except for administrators.
    InternalShown(String),
}

/// What a client reads when the server fails.
pub const INTERNAL_MESSAGE: &str = "The server could not complete the request. Try again; if it \
     keeps failing, ask the administrator to look at the server log.";

impl ApiError {
    /// The message the client gets.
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
            | ApiError::InternalShown(msg) => msg,
            ApiError::Internal(_) => INTERNAL_MESSAGE,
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
            ApiError::Internal(_) | ApiError::InternalShown(_) => Status::InternalServerError,
        }
    }
}

impl<'r> Responder<'r, 'static> for ApiError {
    fn respond_to(self, req: &'r Request<'_>) -> rocket::response::Result<'static> {
        let status = self.status();
        if let ApiError::Internal(detail) | ApiError::InternalShown(detail) = &self {
            // `{:?}` keeps the entry on one line. No query string: it can hold user text.
            eprintln!("[marreq] {} {}: {detail:?}", req.method(), req.uri().path());
        }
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
            RepoError::Db(DieselError::NotFound) => ApiError::NotFound("record not found".into()),
            RepoError::Db(DieselError::DatabaseError(kind, info)) => {
                match constraint_message(kind, info.as_ref()) {
                    Some(message) => {
                        eprintln!("[marreq] refused by the database: {:?}", info.message());
                        ApiError::BadRequest(message.into())
                    }
                    None => ApiError::Internal(format!("database error: {}", info.message())),
                }
            }
            RepoError::Db(err) => ApiError::Internal(format!("database error: {err}")),
            RepoError::Pool(err) => ApiError::Internal(format!("connection pool error: {err}")),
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

#[cfg(test)]
mod tests {
    use super::*;
    use diesel::result::DatabaseErrorKind;

    #[test]
    fn clients_do_not_get_the_details_of_a_server_failure() {
        let database = |kind, text: &str| {
            ApiError::from(RepoError::Db(DieselError::DatabaseError(
                kind,
                Box::new(text.to_string()),
            )))
        };
        for error in [
            ApiError::Internal("LLM error: key sk-secret refused".into()),
            RepoError::Pool("no route to secret-host".into()).into(),
            database(DatabaseErrorKind::Unknown, "syntax error in secret query"),
        ] {
            assert_eq!(error.status(), Status::InternalServerError);
            assert_eq!(error.message(), INTERNAL_MESSAGE);
        }
        let duplicate = database(DatabaseErrorKind::UniqueViolation, "secret_table_key");
        assert_eq!(duplicate.status(), Status::BadRequest);
        assert!(!duplicate.message().contains("secret"));
    }
}
