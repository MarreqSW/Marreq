// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Marreq

//! Server-side session tokens.
//!
//! Replaces the previous "private cookie carries the user_id" scheme with a
//! random opaque token whose SHA-256 hash is stored in the `sessions` table.
//! The cookie is still a Rocket *private* cookie (AEAD-encrypted at rest in
//! the browser) but the value is now an unguessable token, and revocation
//! works by deleting the row (single-device logout, password change, or
//! "log out everywhere"). Mirrors the existing [`crate::models::EmailToken`]
//! design.
//!
//! Lifetimes (absolute and idle) come from
//! [`crate::auth::session_config::SessionConfig`] (issue #285).

use crate::app::AppState;
use crate::auth::session_config::SessionConfig;
use crate::models::entities::{NewSession, Session};
use crate::repository::SessionRepository;
use crate::repository::errors::RepoError;
use base64::Engine;
use rocket::http::{Cookie, CookieJar, SameSite};
use sha2::{Digest, Sha256};

/// Name of the session cookie when using HTTPS (OWASP ASVS V3.3.1/V3.3.2).
/// The `__Host-` prefix requires Secure, Path=/, no Domain; browsers reject it on HTTP.
pub const SESSION_COOKIE: &str = "__Host-session";

/// Name used when not using HTTPS (e.g. localhost).
const SESSION_COOKIE_INSECURE: &str = "session";

/// 256 bits of entropy → base64url ≈ 43 chars.
const TOKEN_BYTES: usize = 32;

/// Whether cookies must carry `Secure` (`MARREQ_SECURE_SESSION_COOKIE`).
pub(crate) fn secure_cookies() -> bool {
    crate::config::AppConfig::try_current().is_some_and(|c| c.secure_session_cookie)
}

fn cookie_name() -> &'static str {
    if secure_cookies() {
        SESSION_COOKIE
    } else {
        SESSION_COOKIE_INSECURE
    }
}

/// Cookie-name reported for tests/assertions in the current environment.
pub fn session_cookie_name_for_request() -> &'static str {
    cookie_name()
}

fn generate_raw_token() -> String {
    use rand::Rng;
    let mut buf = [0u8; TOKEN_BYTES];
    rand::rng().fill_bytes(&mut buf);
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(buf)
}

/// Hash the raw cookie value to the form stored in `sessions.token_hash`.
pub fn hash_token(raw: &str) -> String {
    let digest = Sha256::digest(raw.as_bytes());
    let mut out = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write;
        write!(out, "{:02x}", b).expect("write to String");
    }
    out
}

fn build_cookie(name: &'static str, value: String) -> Cookie<'static> {
    let mut cookie = Cookie::new(name, value);
    cookie.set_path("/");
    cookie.set_http_only(true);
    cookie.set_same_site(SameSite::Lax);
    if name == SESSION_COOKIE {
        cookie.set_secure(true);
    }
    cookie
}

/// Issue a fresh session for `user_id`: insert a row and set the cookie.
///
/// Caller already holds the repository write lock (e.g. `state.repo_write()`)
/// because this is normally invoked from a write-side handler such as login.
/// On any repository error the cookie is *not* set, so the caller will see
/// the request as unauthenticated rather than a fake authenticated one.
pub fn set_session_cookie<R: SessionRepository>(
    cookies: &CookieJar<'_>,
    repo: &mut R,
    user_id: i32,
    user_agent: Option<String>,
    ip_addr: Option<String>,
) -> Result<(), RepoError> {
    let raw = generate_raw_token();
    let token_hash = hash_token(&raw);
    let expires_at = SessionConfig::current().expires_at(chrono::Utc::now().naive_utc());

    let new = NewSession {
        token_hash,
        user_id,
        expires_at,
        user_agent,
        ip_addr,
    };

    repo.create_session(&new)?;
    cookies.add_private(build_cookie(cookie_name(), raw));
    Ok(())
}

/// The session of the cookie. `Ok(None)` means there is none; an error means
/// that the database could not tell, which must not end the session.
fn active_session<R: SessionRepository>(
    cookies: &CookieJar<'_>,
    repo: &R,
) -> Result<Option<Session>, RepoError> {
    let Some(raw) = [SESSION_COOKIE, SESSION_COOKIE_INSECURE]
        .into_iter()
        .find_map(|n| cookies.get_private(n).map(|c| c.value().to_owned()))
    else {
        return Ok(None);
    };
    let token_hash = hash_token(&raw);
    let cutoffs = SessionConfig::current().cutoffs(chrono::Utc::now().naive_utc());
    repo.find_active_session(&token_hash, &cutoffs)
}

/// Resolve the cookie to a `user_id`, validating the session against the DB.
/// Returns `None` if no cookie, an unknown token, a session past its absolute
/// or idle limit, or a database error.
///
/// This does not record activity; the authenticating guards use
/// [`authenticate_session_via_state`], which does.
pub fn read_session_user_id<R: SessionRepository>(
    cookies: &CookieJar<'_>,
    repo: &R,
) -> Option<i32> {
    active_session(cookies, repo).ok()?.map(|s| s.user_id)
}

/// Variant for callers that only have an [`AppState`] in hand and don't
/// already hold a lock. Acquires a *read* lock for the lookup, and reports
/// errors apart from "no session".
pub fn read_session_user_id_via_state(
    cookies: &CookieJar<'_>,
    state: &AppState,
) -> Result<Option<i32>, RepoError> {
    let repo = state.try_repo_read()?;
    Ok(active_session(cookies, &*repo)?.map(|s| s.user_id))
}

/// Request header that marks automatic requests (e.g. notification polling):
/// they authenticate as usual but do not count as activity for the idle limit.
pub const BACKGROUND_REQUEST_HEADER: &str = "X-Marreq-Background";

/// Whether the request carries `X-Marreq-Background: 1`.
pub fn is_background_request(request: &rocket::Request<'_>) -> bool {
    request.headers().get_one(BACKGROUND_REQUEST_HEADER) == Some("1")
}

/// Resolve the cookie to a `user_id` like [`read_session_user_id`] and record
/// the activity: `last_seen_at` is refreshed when it is older than
/// [`SessionConfig::touch_interval`] (a write at most once per interval), and
/// not at all for `background` requests. Touch failures are ignored; a failed
/// lookup is an error, not a missing session.
pub fn authenticate_session_via_state(
    cookies: &CookieJar<'_>,
    state: &AppState,
    background: bool,
) -> Result<Option<i32>, RepoError> {
    let session = {
        let repo = state.try_repo_read()?;
        active_session(cookies, &*repo)?
    };
    let Some(session) = session else {
        return Ok(None);
    };
    if !background {
        let config = SessionConfig::current();
        let now = chrono::Utc::now().naive_utc();
        let older_than = now
            - chrono::Duration::from_std(config.touch_interval()).unwrap_or(chrono::Duration::MAX);
        if session.last_seen_at < older_than
            && let Ok(mut repo) = state.try_repo_write()
            && let Err(e) = repo.touch_session(&session.token_hash, now, older_than)
        {
            eprintln!("[marreq] session: could not record activity ({e:?})");
        }
    }
    Ok(Some(session.user_id))
}

/// Revoke the current session (if any) and clear the cookies.
pub fn clear_session_cookie<R: SessionRepository>(cookies: &CookieJar<'_>, repo: &mut R) {
    for name in [SESSION_COOKIE, SESSION_COOKIE_INSECURE] {
        if let Some(c) = cookies.get_private(name) {
            let token_hash = hash_token(c.value());
            let _ = repo.delete_session(&token_hash);
        }
        let mut cookie = Cookie::new(name, "");
        cookie.set_path("/");
        if name == SESSION_COOKIE {
            cookie.set_secure(true);
        }
        cookie.set_same_site(SameSite::Strict);
        cookies.remove_private(cookie);
    }
}

/// Variant of [`clear_session_cookie`] that acquires the write lock itself.
pub fn clear_session_cookie_via_state(cookies: &CookieJar<'_>, state: &AppState) {
    if let Ok(mut repo) = state.try_repo_write() {
        clear_session_cookie(cookies, &mut *repo);
    }
}

/// Revoke every session belonging to `user_id`. Use after password change.
pub fn revoke_all_user_sessions<R: SessionRepository>(repo: &mut R, user_id: i32) {
    let _ = repo.delete_user_sessions(user_id);
}

/// How often [`SessionSweep`] deletes expired sessions.
pub const SESSION_SWEEP_INTERVAL: std::time::Duration = std::time::Duration::from_secs(60 * 60);

/// Liftoff fairing that deletes sessions past their absolute or idle limit
/// every [`SESSION_SWEEP_INTERVAL`]. Lookups already reject them; this only
/// keeps the table small. The delete is idempotent, so every replica may run it.
pub struct SessionSweep;

#[rocket::async_trait]
impl rocket::fairing::Fairing for SessionSweep {
    fn info(&self) -> rocket::fairing::Info {
        rocket::fairing::Info {
            name: "Expired session sweep",
            kind: rocket::fairing::Kind::Liftoff,
        }
    }

    async fn on_liftoff(&self, rocket: &rocket::Rocket<rocket::Orbit>) {
        let Some(state) = rocket.state::<AppState>().cloned() else {
            return;
        };
        rocket::tokio::spawn(async move {
            let mut tick = rocket::tokio::time::interval(SESSION_SWEEP_INTERVAL);
            loop {
                tick.tick().await;
                let state = state.clone();
                let swept = rocket::tokio::task::spawn_blocking(move || {
                    let cutoffs = SessionConfig::current().cutoffs(chrono::Utc::now().naive_utc());
                    let mut repo = state.try_repo_write().map_err(|e| e.to_string())?;
                    repo.purge_expired_sessions(&cutoffs)
                        .map_err(|e| e.to_string())
                })
                .await;
                if let Ok(Err(e)) = swept {
                    eprintln!("[marreq] expired session sweep failed: {e:?}");
                }
            }
        });
    }
}

/// Test helper: insert a session row for `user_id` and return the cookie that
/// authenticates as that user. Tests call this *after* constructing the
/// Rocket [`AppState`] but before launching the [`rocket::local::blocking::Client`].
#[cfg(any(test, feature = "test-helpers"))]
pub fn test_session_cookie_for(state: &AppState, user_id: i32) -> Cookie<'static> {
    let raw = generate_raw_token();
    let token_hash = hash_token(&raw);
    let expires_at = SessionConfig::current().expires_at(chrono::Utc::now().naive_utc());
    let new = NewSession {
        token_hash,
        user_id,
        expires_at,
        user_agent: None,
        ip_addr: None,
    };
    state
        .repo_write()
        .create_session(&new)
        .expect("create test session");
    build_cookie(cookie_name(), raw)
}
