// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Marreq

//! API-specific request guards that avoid triggering HTML 401 catchers.

use rocket::Request;
use rocket::http::Status;
use rocket::request::{FromRequest, Outcome};

use crate::app::AppState;
use crate::auth::session::{authenticate_session_via_state, is_background_request};
use crate::models::User;
use crate::repository::UserRepository;
use crate::repository::errors::RepoError;

/// Authenticated user for JSON API routes. Missing session yields `Success(None)` so handlers
/// return `ApiError::Unauthorized` (JSON) instead of the global HTML `401` catcher.
pub struct OptionalSessionUser(pub Option<User>);

#[rocket::async_trait]
impl<'r> FromRequest<'r> for OptionalSessionUser {
    type Error = ();

    async fn from_request(request: &'r Request<'_>) -> Outcome<Self, Self::Error> {
        let cookies = request.cookies();

        let state = match request.rocket().state::<AppState>() {
            Some(s) => s.clone(),
            None => return Outcome::Error((Status::InternalServerError, ())),
        };

        let user_id =
            match authenticate_session_via_state(cookies, &state, is_background_request(request)) {
                Ok(Some(id)) => id,
                Ok(None) => return Outcome::Success(OptionalSessionUser(None)),
                Err(_) => return Outcome::Error((Status::InternalServerError, ())),
            };

        let result = rocket::tokio::task::spawn_blocking(move || {
            let guard = state.try_repo_read()?;
            guard.get_user_uncached(user_id)
        })
        .await;

        match result {
            Ok(Ok(user)) => Outcome::Success(OptionalSessionUser(Some(user))),
            Ok(Err(RepoError::NotFound)) => Outcome::Success(OptionalSessionUser(None)),
            Ok(Err(_)) => Outcome::Error((Status::InternalServerError, ())),
            Err(_) => Outcome::Error((Status::InternalServerError, ())),
        }
    }
}
