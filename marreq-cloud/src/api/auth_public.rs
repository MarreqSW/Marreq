// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Marreq

//! Cloud-only public authentication endpoints: registration, email
//! verification, and password reset. Mounted by [`crate::routes::routes`]
//! into the `marreq-cloud` binary; not present in `marreq-server`.
//!
//! Anyone can call these, so they are limited per client address, they do
//! their password hashing and database work off Rocket's few async workers, and
//! their answers do not tell whether an email address has an account.

use std::net::IpAddr;
use std::sync::LazyLock;
use std::time::Duration;

use rocket::http::Status;
use rocket::serde::json::{Json, json};
use rocket::tokio::{sync::Semaphore, task::spawn_blocking, time};
use rocket::{get, post};

use crate::services::ip_limiter::HourlyIpLimiter;
use crate::services::registration_service::{RegistrationError, RegistrationService, TokenError};
use marreq_core::api::error::{ApiError, ApiResult};
use marreq_core::api::prelude::*;
use marreq_core::models::forms::{
    ForgotPasswordRequest, RegistrationRequest, ResetPasswordRequest,
};

static REGISTRATIONS: LazyLock<HourlyIpLimiter> = LazyLock::new(|| HourlyIpLimiter::new(20));
static RESET_REQUESTS: LazyLock<HourlyIpLimiter> = LazyLock::new(|| HourlyIpLimiter::new(20));
static RESETS: LazyLock<HourlyIpLimiter> = LazyLock::new(|| HourlyIpLimiter::new(20));

/// Registrations and resets worked on at once. Each hashes a password, which
/// keeps a core busy and takes 19 MiB.
static PASSWORD_WORK: LazyLock<Semaphore> = LazyLock::new(|| {
    Semaphore::new(std::thread::available_parallelism().map_or(1, |cores| cores.get().div_ceil(2)))
});

/// Shortest time to an answer that must not tell whether an account exists. The
/// work itself takes longer when there is something to write.
const MIN_ANSWER_TIME: Duration = Duration::from_millis(500);

fn check_limit(limiter: &HourlyIpLimiter, client_ip: Option<IpAddr>) -> ApiResult<()> {
    if client_ip.is_some_and(|ip| !limiter.allow(ip)) {
        return Err(ApiError::TooManyRequests(
            "Too many requests. Please try again later.".into(),
        ));
    }
    Ok(())
}

async fn blocking<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> ApiResult<T> {
    spawn_blocking(work)
        .await
        .map_err(|_| ApiError::Internal("request failed".into()))
}

/// [`blocking`] work that hashes a password, a few at a time.
async fn password_work<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> ApiResult<T> {
    let _permit = PASSWORD_WORK
        .acquire()
        .await
        .map_err(|_| ApiError::Internal("request failed".into()))?;
    blocking(work).await
}

#[post("/auth/register", data = "<body>", format = "json")]
pub async fn auth_register(
    body: Json<RegistrationRequest>,
    state: &State<AppState>,
    client_ip: Option<IpAddr>,
) -> ApiResult<(Status, Json<serde_json::Value>)> {
    check_limit(&REGISTRATIONS, client_ip)?;
    let (app, request) = (state.inner().clone(), body.into_inner());
    let (result, answer_at) = password_work(move || {
        let answer_at = time::Instant::now() + MIN_ANSWER_TIME;
        (RegistrationService::new(&app).register(request), answer_at)
    })
    .await?;
    match result {
        // The same answer, at the same time, whether or not the email was new.
        Ok(_) | Err(RegistrationError::EmailTaken) => {
            time::sleep_until(answer_at).await;
            Ok((Status::Created, Json(json!({ "status": "ok" }))))
        }
        Err(RegistrationError::BadInput(msg)) => Err(ApiError::BadRequest(msg)),
        Err(RegistrationError::UsernameTaken) => {
            Err(ApiError::BadRequest("username already taken".into()))
        }
        Err(RegistrationError::Repo(e)) => Err(e.into()),
    }
}

#[get("/auth/verify-email?<token>")]
pub fn auth_verify_email(
    token: String,
    state: &State<AppState>,
) -> ApiResult<Json<serde_json::Value>> {
    let service = RegistrationService::new(state);
    match service.verify_email(&token) {
        Ok(_) => Ok(Json(json!({ "status": "ok" }))),
        Err(TokenError::NotFound) | Err(TokenError::Invalid) => {
            Err(ApiError::BadRequest("invalid or already-used token".into()))
        }
        Err(TokenError::Expired) => Err(ApiError::BadRequest("token has expired".into())),
        Err(TokenError::PasswordPolicy(m)) => Err(ApiError::BadRequest(m)),
        Err(TokenError::Repo(e)) => Err(e.into()),
    }
}

#[post("/auth/forgot-password", data = "<body>", format = "json")]
pub async fn auth_forgot_password(
    body: Json<ForgotPasswordRequest>,
    state: &State<AppState>,
    client_ip: Option<IpAddr>,
) -> ApiResult<Json<serde_json::Value>> {
    check_limit(&RESET_REQUESTS, client_ip)?;
    let answer_at = time::Instant::now() + MIN_ANSWER_TIME;
    let (app, request) = (state.inner().clone(), body.into_inner());
    // Always report success, regardless of whether the email exists, to avoid
    // user enumeration.
    let result =
        blocking(move || RegistrationService::new(&app).request_password_reset(&request.email))
            .await;
    if let Ok(Err(e)) = result {
        rocket::error!("password reset request failed: {e}");
    }
    time::sleep_until(answer_at).await;
    Ok(Json(json!({ "status": "ok" })))
}

#[post("/auth/reset-password", data = "<body>", format = "json")]
pub async fn auth_reset_password(
    body: Json<ResetPasswordRequest>,
    state: &State<AppState>,
    client_ip: Option<IpAddr>,
) -> ApiResult<Json<serde_json::Value>> {
    check_limit(&RESETS, client_ip)?;
    let (app, payload) = (state.inner().clone(), body.into_inner());
    let result = password_work(move || {
        RegistrationService::new(&app).reset_password(&payload.token, &payload.new_password)
    })
    .await?;
    match result {
        Ok(_) => Ok(Json(json!({ "status": "ok" }))),
        Err(TokenError::NotFound) | Err(TokenError::Invalid) => {
            Err(ApiError::BadRequest("invalid or already-used token".into()))
        }
        Err(TokenError::Expired) => Err(ApiError::BadRequest("token has expired".into())),
        Err(TokenError::PasswordPolicy(m)) => Err(ApiError::BadRequest(m)),
        Err(TokenError::Repo(e)) => Err(e.into()),
    }
}
