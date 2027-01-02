// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Marreq

use diesel::result::{DatabaseErrorInformation, DatabaseErrorKind, Error as DieselError};
use thiserror::Error;

/// `Display` is for people: these messages reach API clients and import
/// reports, so they never repeat what the database or the connection pool
/// said. Write `{error:?}` to a log to keep the details.
#[derive(Debug, Error)]
pub enum RepoError {
    #[error("not found")]
    NotFound,
    #[error("{}", database_message(.0))]
    Db(#[from] DieselError),
    #[error("the database is not available")]
    Pool(String),
    #[error("bad input: {0}")]
    BadInput(String),
    #[error("conflict: {0}")]
    Conflict(String),
    #[error("unauthorized")]
    Unauthorized,
    /// A uniqueness constraint was violated (e.g. duplicate username or email).
    #[error("duplicate: {0}")]
    Duplicate(String),
    /// A row was rejected because it would cross a project boundary.
    #[error("cross-project violation: {0}")]
    CrossProjectViolation(String),
    /// The project is archived and therefore read-only (issue #381).
    #[error("{}", ARCHIVED_MESSAGE)]
    Archived,
}

/// What a person may read about a database error.
fn database_message(error: &DieselError) -> &str {
    match error {
        DieselError::NotFound => "record not found",
        DieselError::DatabaseError(kind, info) => constraint_message(*kind, info.as_ref())
            .unwrap_or("the database could not complete the operation"),
        _ => "the database could not complete the operation",
    }
}

/// The message for a violated constraint; `None` for any other kind of error.
pub fn constraint_message(
    kind: DatabaseErrorKind,
    info: &(dyn DatabaseErrorInformation + Send + Sync),
) -> Option<&'static str> {
    Some(match (kind, info.constraint_name()) {
        // Raised by the trigger that keeps requirement links acyclic.
        (_, Some("requirement_version_links_no_self_link")) => {
            "a requirement cannot be linked to itself"
        }
        (_, Some("requirement_version_links_no_cycles")) => {
            "this link would create a cycle of requirements"
        }
        (DatabaseErrorKind::UniqueViolation, _) => "a record with the same values already exists",
        (DatabaseErrorKind::ForeignKeyViolation, _) => {
            "the record refers to one that does not exist, or is still in use by others"
        }
        (DatabaseErrorKind::CheckViolation, _) => "a value is not allowed",
        (DatabaseErrorKind::NotNullViolation, _) => "a required value is missing",
        _ => return None,
    })
}

/// Message for a change refused because the project is archived.
pub const ARCHIVED_MESSAGE: &str = "This project is archived; unarchive it to make changes.";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repo_error_not_found_display() {
        let error = RepoError::NotFound;
        let display = format!("{}", error);
        assert_eq!(display, "not found");
    }

    #[test]
    fn repo_error_pool_display() {
        let error = RepoError::Pool("could not reach db.internal".to_string());
        assert_eq!(error.to_string(), "the database is not available");
        assert!(format!("{error:?}").contains("db.internal"));
    }

    #[test]
    fn database_errors_do_not_repeat_what_the_database_said() {
        let raw = "duplicate key value violates unique constraint \"secret_table_key\"";
        for (kind, expected) in [
            (DatabaseErrorKind::UniqueViolation, "already exists"),
            (DatabaseErrorKind::ForeignKeyViolation, "does not exist"),
            (DatabaseErrorKind::CheckViolation, "not allowed"),
            (DatabaseErrorKind::NotNullViolation, "missing"),
            (DatabaseErrorKind::Unknown, "could not complete"),
        ] {
            let error = RepoError::Db(DieselError::DatabaseError(kind, Box::new(raw.to_string())));
            let shown = error.to_string();
            assert!(shown.contains(expected), "{shown}");
            assert!(!shown.contains("secret_table"), "{shown}");
            // The log still gets everything.
            assert!(format!("{error:?}").contains("secret_table"));
        }
    }

    #[test]
    fn repo_error_bad_input_display() {
        let error = RepoError::BadInput("invalid input".to_string());
        let display = format!("{}", error);
        assert_eq!(display, "bad input: invalid input");
    }

    #[test]
    fn repo_error_unauthorized_display() {
        let error = RepoError::Unauthorized;
        let display = format!("{}", error);
        assert_eq!(display, "unauthorized");
    }

    #[test]
    fn repo_error_db_from_diesel_error() {
        let diesel_error = DieselError::NotFound;
        let repo_error: RepoError = diesel_error.into();
        match repo_error {
            RepoError::Db(_) => {}
            _ => panic!("Expected Db variant"),
        }
    }

    #[test]
    fn repo_error_debug() {
        let error = RepoError::NotFound;
        let debug = format!("{:?}", error);
        assert!(debug.contains("NotFound"));
    }

    #[test]
    fn repo_error_bad_input_with_empty_string() {
        let error = RepoError::BadInput("".to_string());
        let display = format!("{}", error);
        assert_eq!(display, "bad input: ");
    }

    #[test]
    fn repo_error_bad_input_with_long_message() {
        let message = "A".repeat(1000);
        let error = RepoError::BadInput(message.clone());
        let display = format!("{}", error);
        assert_eq!(display, format!("bad input: {}", message));
    }
}
