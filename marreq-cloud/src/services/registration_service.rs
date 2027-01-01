// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Marreq

//! Cloud-only self-service registration, email verification, and password reset.
//!
//! This module lives in the `marreq-cloud` binary crate and is therefore
//! compiled only when building the hosted SaaS deployment. The
//! corresponding routes are mounted by `marreq_cloud::routes::routes()`
//! and are not present in the `marreq-server` binary.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use chrono::{Duration, Utc};
use rand::Rng;
use rocket::tokio::{runtime::Handle, sync::Semaphore, task::spawn_blocking};
use sha2::{Digest, Sha256};
use thiserror::Error;

use crate::fairings::cloud_admin_bootstrap::site_admin_email;
use marreq_core::app::{AppState, DieselCachedRepo};
use marreq_core::auth::password::hash_password;
use marreq_core::auth::password_policy::{PasswordContext, validate_password};
use marreq_core::models::{EmailToken, NewEmailToken, NewUser, RegistrationRequest, User};
use marreq_core::repository::errors::RepoError;
use marreq_core::repository::{EmailTokensRepository, UserRepository};
use marreq_core::services::UserProvisioningService;
use marreq_core::services::email_sender;
use marreq_core::validation::{sanitize_string, validate_user};

const VERIFY_TOKEN_TTL_HOURS: i64 = 24;
const RESET_TOKEN_TTL_HOURS: i64 = 1;
/// Reset emails one account can be sent per hour, whoever asks for them.
const MAX_RESET_EMAILS_PER_HOUR: i64 = 3;
/// Emails sent at once; the rest wait.
static EMAILS: Semaphore = Semaphore::const_new(4);

#[derive(Debug, Error)]
pub enum RegistrationError {
    #[error("invalid input: {0}")]
    BadInput(String),
    #[error("email already registered")]
    EmailTaken,
    #[error("username already taken")]
    UsernameTaken,
    #[error("repository error: {0}")]
    Repo(#[from] RepoError),
}

#[derive(Debug, Error)]
pub enum TokenError {
    #[error("token not found or already used")]
    NotFound,
    #[error("token has expired")]
    Expired,
    #[error("invalid token format")]
    Invalid,
    #[error("repository error: {0}")]
    Repo(#[from] RepoError),
    #[error("password policy violation: {0}")]
    PasswordPolicy(String),
}

pub struct RegistrationService<'a> {
    state: &'a AppState<DieselCachedRepo>,
}

impl<'a> RegistrationService<'a> {
    pub fn new(state: &'a AppState<DieselCachedRepo>) -> Self {
        Self { state }
    }

    /// Register a new user (Cloud mode only).
    ///
    /// Steps:
    /// 1. Validate input + password policy.
    /// 2. Insert the user with `email_verified = false` and `is_admin = false`.
    /// 3. Create their personal workspace (slug = username).
    /// 4. Mint a verification token and send the email (best-effort).
    ///
    /// The site administrator's address counts as taken: its account is made by
    /// the bootstrap, not by whoever registers the address first.
    pub fn register(&self, request: RegistrationRequest) -> Result<i32, RegistrationError> {
        self.register_except(request, site_admin_email().as_deref())
    }

    fn register_except(
        &self,
        request: RegistrationRequest,
        reserved_email: Option<&str>,
    ) -> Result<i32, RegistrationError> {
        validate_password(
            &request.password,
            PasswordContext {
                username: Some(&request.username),
                email: Some(&request.email),
                full_name: Some(&request.name),
            },
        )
        .map_err(|e| RegistrationError::BadInput(e.to_string()))?;

        let password_hash = hash_password(&request.password)
            .map_err(|e| RegistrationError::BadInput(format!("password hashing failed: {e}")))?;

        let mut new_user = NewUser {
            id: None,
            username: request.username,
            name: request.name,
            email: request.email,
            password_hash: Some(password_hash),
            is_admin: false,
            email_verified: Some(false),
        };
        sanitize_string(&mut new_user.username);
        sanitize_string(&mut new_user.name);
        sanitize_string(&mut new_user.email);
        new_user.username = new_user.username.to_lowercase();
        new_user.email = new_user.email.to_lowercase();

        validate_user(&new_user).map_err(|e| RegistrationError::BadInput(e.to_string()))?;

        let user_id = {
            let mut repo = self.state.repo_write();
            // A taken username is reported before a taken address. In the other
            // order, a username known to be taken would reveal the address.
            if repo.get_user_by_username(&new_user.username)?.is_some() {
                return Err(RegistrationError::UsernameTaken);
            }
            if reserved_email == Some(new_user.email.as_str()) {
                return Err(RegistrationError::EmailTaken);
            }
            UserProvisioningService::create_user_with_personal_workspace(
                &mut *repo, &new_user, true,
            )
            .map_err(map_insert_err)?
            .id
        };

        let plain_token = mint_token();
        let token_hash = sha256_hex(&plain_token);
        let expires_at = (Utc::now() + Duration::hours(VERIFY_TOKEN_TTL_HOURS)).naive_utc();
        {
            let mut repo = self.state.repo_write();
            repo.insert_email_token(&NewEmailToken {
                user_id,
                token_hash,
                purpose: EmailToken::PURPOSE_VERIFY_EMAIL.to_string(),
                expires_at,
            })?;
        }

        send_in_background("verification", move || {
            send_verification_email(&new_user.email, &plain_token)
        });
        Ok(user_id)
    }

    /// Consume a verification token, marking the corresponding user as verified.
    pub fn verify_email(&self, token: &str) -> Result<i32, TokenError> {
        consume_token(
            self.state,
            token,
            EmailToken::PURPOSE_VERIFY_EMAIL,
            |repo, user_id| {
                repo.set_user_email_verified(user_id, true)
                    .map_err(TokenError::from)
            },
        )
    }

    /// Issue a password-reset token for the given email. Always reports success
    /// to the caller to avoid leaking which email addresses are registered, also
    /// when the account already got [`MAX_RESET_EMAILS_PER_HOUR`].
    pub fn request_password_reset(&self, email: &str) -> Result<(), RegistrationError> {
        let normalized = email.trim().to_lowercase();
        let user_opt = {
            let repo = self.state.repo_read();
            repo.get_user_by_email(&normalized)?
        };
        let Some(user) = user_opt else {
            return Ok(());
        };

        let plain_token = mint_token();
        let token_hash = sha256_hex(&plain_token);
        let expires_at = (Utc::now() + Duration::hours(RESET_TOKEN_TTL_HOURS)).naive_utc();
        {
            let mut repo = self.state.repo_write();
            // Tokens live as long as the window, so the unexpired ones are
            // those requested within it.
            let recent = repo.count_unexpired_email_tokens(
                user.id,
                EmailToken::PURPOSE_RESET_PASSWORD,
                Utc::now().naive_utc(),
            )?;
            if recent >= MAX_RESET_EMAILS_PER_HOUR {
                return Ok(());
            }
            repo.insert_email_token(&NewEmailToken {
                user_id: user.id,
                token_hash,
                purpose: EmailToken::PURPOSE_RESET_PASSWORD.to_string(),
                expires_at,
            })?;
        }
        send_in_background("password reset", move || {
            send_password_reset_email(&user.email, &plain_token)
        });
        Ok(())
    }

    /// Consume a reset token and update the user's password. This signs the user
    /// out everywhere and invalidates their other reset links: the reset may be
    /// the answer to a stolen session.
    pub fn reset_password(&self, token: &str, new_password: &str) -> Result<i32, TokenError> {
        let row = self.lookup_token(token, EmailToken::PURPOSE_RESET_PASSWORD)?;
        let user_id = row.user_id;
        let user: User = {
            let repo = self.state.repo_read();
            repo.get_user_by_id(user_id).map_err(TokenError::from)?
        };
        validate_password(
            new_password,
            PasswordContext {
                username: Some(&user.username),
                email: Some(&user.email),
                full_name: Some(&user.name),
            },
        )
        .map_err(|e| TokenError::PasswordPolicy(e.to_string()))?;
        let new_hash = hash_password(new_password)
            .map_err(|e| TokenError::PasswordPolicy(format!("hashing failed: {e}")))?;

        self.state
            .repo_write()
            .reset_password_with_token(row.id, &new_hash)
            .map_err(|e| match e {
                // Another request used the token first.
                RepoError::NotFound => TokenError::NotFound,
                e => TokenError::Repo(e),
            })?;
        Ok(user_id)
    }

    fn lookup_token(&self, token: &str, purpose: &str) -> Result<EmailToken, TokenError> {
        if token.is_empty() {
            return Err(TokenError::Invalid);
        }
        let token_hash = sha256_hex(token);
        let repo = self.state.repo_read();
        let row = repo
            .find_email_token_by_hash(&token_hash)?
            .ok_or(TokenError::NotFound)?;
        if row.purpose != purpose || row.used_at.is_some() {
            return Err(TokenError::NotFound);
        }
        if row.expires_at < Utc::now().naive_utc() {
            return Err(TokenError::Expired);
        }
        Ok(row)
    }
}

fn consume_token<F>(
    state: &AppState<DieselCachedRepo>,
    token: &str,
    purpose: &str,
    apply: F,
) -> Result<i32, TokenError>
where
    F: FnOnce(&mut DieselCachedRepo, i32) -> Result<(), TokenError>,
{
    if token.is_empty() {
        return Err(TokenError::Invalid);
    }
    let token_hash = sha256_hex(token);
    let mut repo = state.repo_write();
    let row = repo
        .find_email_token_by_hash(&token_hash)?
        .ok_or(TokenError::NotFound)?;
    if row.purpose != purpose || row.used_at.is_some() {
        return Err(TokenError::NotFound);
    }
    if row.expires_at < Utc::now().naive_utc() {
        return Err(TokenError::Expired);
    }
    apply(&mut repo, row.user_id)?;
    repo.mark_email_token_used(row.id)?;
    Ok(row.user_id)
}

fn map_insert_err(e: RepoError) -> RegistrationError {
    match e {
        RepoError::Duplicate(msg) if msg.to_lowercase().contains("email") => {
            RegistrationError::EmailTaken
        }
        RepoError::Duplicate(_) => RegistrationError::UsernameTaken,
        other => RegistrationError::Repo(other),
    }
}

fn mint_token() -> String {
    let mut buf = [0u8; 32];
    rand::rng().fill_bytes(&mut buf);
    URL_SAFE_NO_PAD.encode(buf)
}

fn sha256_hex(input: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(input.as_bytes());
    let digest = hasher.finalize();
    let mut s = String::with_capacity(digest.len() * 2);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(s, "{b:02x}");
    }
    s
}

/// Send an email without making the request wait: the mail server may be slow,
/// and the wait would tell the client that an email was sent. A failure is only
/// logged. Outside a Tokio runtime (unit tests) it sends at once.
fn send_in_background<E: std::fmt::Display + Send + 'static>(
    what: &'static str,
    send: impl FnOnce() -> Result<(), E> + Send + 'static,
) {
    let send = move || {
        if let Err(e) = send() {
            rocket::error!("could not send a {what} email: {e}");
        }
    };
    match Handle::try_current() {
        Ok(runtime) => {
            runtime.spawn(async move {
                let _permit = EMAILS.acquire().await;
                let _ = spawn_blocking(send).await;
            });
        }
        Err(_) => send(),
    }
}

fn public_base_url() -> String {
    marreq_core::config::AppConfig::try_current()
        .map(|c| c.public_base_url.clone())
        .unwrap_or_else(|| "http://localhost:8000".into())
}

fn send_verification_email(to: &str, token: &str) -> Result<(), email_sender::EmailError> {
    let url = format!(
        "{}/verify-email?token={}",
        public_base_url(),
        urlencoding::encode(token)
    );
    email_sender::send_email(
        to,
        "Verify your Marreq email",
        &format!(
            "Welcome to Marreq!\n\nPlease verify your email address by visiting:\n{url}\n\nThis link expires in {VERIFY_TOKEN_TTL_HOURS} hours."
        ),
    )
}

fn send_password_reset_email(to: &str, token: &str) -> Result<(), email_sender::EmailError> {
    let url = format!(
        "{}/reset-password?token={}",
        public_base_url(),
        urlencoding::encode(token)
    );
    email_sender::send_email(
        to,
        "Reset your Marreq password",
        &format!(
            "A password reset was requested for your Marreq account. If this was you, visit:\n{url}\n\nThis link expires in {RESET_TOKEN_TTL_HOURS} hour(s). If you did not request this, you can ignore this message."
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use marreq_core::auth::password::verify_password;
    use marreq_core::models::NewWorkspace;
    use marreq_core::models::entities::NewSession;
    use marreq_core::repository::diesel_repo_mock::DieselRepoMock;
    use marreq_core::repository::{CacheRepository, SessionRepository, WorkspacesRepository};
    use std::sync::{Arc, RwLock};

    fn state_with_repo(repo: DieselRepoMock) -> AppState<DieselCachedRepo> {
        AppState {
            repo: Arc::new(RwLock::new(CacheRepository::new(repo, 0))),
        }
    }

    fn registration_request(username: &str, email: &str) -> RegistrationRequest {
        RegistrationRequest {
            username: username.into(),
            name: "Alice Example".into(),
            email: email.into(),
            password: "CobaltRiver!Vacuum88".into(),
        }
    }

    #[test]
    fn register_creates_unverified_user_and_personal_workspace() {
        let state = state_with_repo(DieselRepoMock::default());
        let service = RegistrationService::new(&state);

        let user_id = service
            .register(registration_request("Alice", "Alice@Example.COM"))
            .unwrap();

        let repo = state.repo_read();
        let user = repo.get_user_by_id(user_id).unwrap();
        assert_eq!(user.username, "alice");
        assert_eq!(user.email, "alice@example.com");
        assert!(!user.email_verified);

        let workspace = repo
            .get_personal_workspace_for_user(user_id)
            .unwrap()
            .unwrap();
        assert_eq!(workspace.slug, "alice");
        assert_eq!(workspace.kind, "personal");
    }

    #[test]
    fn register_refuses_the_site_admin_address() {
        let state = state_with_repo(DieselRepoMock::default());
        let service = RegistrationService::new(&state);

        assert!(matches!(
            service.register_except(
                registration_request("mallory", " Admin@Example.com "),
                Some("admin@example.com"),
            ),
            Err(RegistrationError::EmailTaken)
        ));
        assert!(state.repo_read().get_users_all().unwrap().is_empty());

        service
            .register_except(registration_request("bob", "bob@example.com"), None)
            .unwrap();
        for email in ["admin@example.com", "bob@example.com", "new@example.com"] {
            assert!(
                matches!(
                    service.register_except(
                        registration_request("bob", email),
                        Some("admin@example.com"),
                    ),
                    Err(RegistrationError::UsernameTaken)
                ),
                "{email}"
            );
        }
    }

    #[test]
    fn register_uses_numbered_workspace_slug_when_username_slug_is_taken() {
        let mut repo = DieselRepoMock::default();
        repo.insert_workspace(&NewWorkspace {
            slug: "alice".into(),
            name: "Existing Alice".into(),
            owner_user_id: 999,
            kind: "personal".into(),
        })
        .unwrap();
        let state = state_with_repo(repo);
        let service = RegistrationService::new(&state);

        let user_id = service
            .register(registration_request("Alice", "alice@example.com"))
            .unwrap();

        let workspace = state
            .repo_read()
            .get_personal_workspace_for_user(user_id)
            .unwrap()
            .unwrap();
        assert_eq!(workspace.slug, "alice-2");
    }

    #[test]
    fn verify_email_consumes_matching_token() {
        let mut repo = DieselRepoMock::default();
        let user_id = repo
            .insert_user(&NewUser {
                id: None,
                username: "alice".into(),
                name: "Alice Example".into(),
                email: "alice@example.com".into(),
                password_hash: Some("hash".into()),
                is_admin: false,
                email_verified: Some(false),
            })
            .unwrap();
        let token = "plain-token";
        repo.insert_email_token(&NewEmailToken {
            user_id,
            token_hash: sha256_hex(token),
            purpose: EmailToken::PURPOSE_VERIFY_EMAIL.into(),
            expires_at: (Utc::now() + Duration::hours(1)).naive_utc(),
        })
        .unwrap();
        let state = state_with_repo(repo);
        let service = RegistrationService::new(&state);

        assert_eq!(service.verify_email(token).unwrap(), user_id);

        let repo = state.repo_read();
        assert!(repo.get_user_by_id(user_id).unwrap().email_verified);
        assert!(
            repo.find_email_token_by_hash(&sha256_hex(token))
                .unwrap()
                .unwrap()
                .used_at
                .is_some()
        );
        drop(repo);

        assert!(matches!(
            service.verify_email(token),
            Err(TokenError::NotFound)
        ));
    }

    #[test]
    fn reset_password_rejects_expired_token() {
        let mut repo = DieselRepoMock::default();
        let user_id = repo
            .insert_user(&NewUser {
                id: None,
                username: "alice".into(),
                name: "Alice Example".into(),
                email: "alice@example.com".into(),
                password_hash: Some("old-hash".into()),
                is_admin: false,
                email_verified: Some(true),
            })
            .unwrap();
        repo.insert_email_token(&NewEmailToken {
            user_id,
            token_hash: sha256_hex("expired-token"),
            purpose: EmailToken::PURPOSE_RESET_PASSWORD.into(),
            expires_at: (Utc::now() - Duration::hours(1)).naive_utc(),
        })
        .unwrap();
        let state = state_with_repo(repo);
        let service = RegistrationService::new(&state);

        assert!(matches!(
            service.reset_password("expired-token", "Another!Strong_2026"),
            Err(TokenError::Expired)
        ));
    }

    #[test]
    fn reset_password_ends_sessions_and_other_reset_links() {
        let mut repo = DieselRepoMock::default();
        let mut ids = Vec::new();
        for name in ["alice", "bob"] {
            let user_id = repo
                .insert_user(&NewUser {
                    id: None,
                    username: name.into(),
                    name: name.into(),
                    email: format!("{name}@example.com"),
                    password_hash: Some("old-hash".into()),
                    is_admin: false,
                    email_verified: Some(true),
                })
                .unwrap();
            repo.create_session(&NewSession {
                token_hash: sha256_hex(name),
                user_id,
                expires_at: (Utc::now() + Duration::days(1)).naive_utc(),
                user_agent: None,
                ip_addr: None,
            })
            .unwrap();
            ids.push(user_id);
        }
        let (first, second) = (mint_token(), mint_token());
        for token in [&first, &second] {
            repo.insert_email_token(&NewEmailToken {
                user_id: ids[0],
                token_hash: sha256_hex(token),
                purpose: EmailToken::PURPOSE_RESET_PASSWORD.into(),
                expires_at: (Utc::now() + Duration::hours(1)).naive_utc(),
            })
            .unwrap();
        }
        let state = state_with_repo(repo);
        let service = RegistrationService::new(&state);
        // Random and long enough for the password policy. Hexadecimal, so that it
        // cannot contain a word the policy refuses, such as "com" of the address.
        let new_password = format!("Aa1!{}", sha256_hex(&mint_token()));

        assert_eq!(
            service.reset_password(&first, &new_password).unwrap(),
            ids[0]
        );

        {
            let repo = state.repo_read();
            let signed_in: Vec<i32> = repo
                .inner_repo()
                .sessions
                .iter()
                .map(|s| s.user_id)
                .collect();
            assert_eq!(signed_in, vec![ids[1]], "only the other user stays");
            let hash = repo.inner_repo().users[&ids[0]].password_hash.clone();
            assert!(verify_password(&new_password, &hash.unwrap()).unwrap());
        }
        for used in [&first, &second] {
            assert!(matches!(
                service.reset_password(used, &new_password),
                Err(TokenError::NotFound)
            ));
        }
    }

    #[test]
    fn request_password_reset_for_unknown_email_is_not_an_error() {
        let state = state_with_repo(DieselRepoMock::default());
        let service = RegistrationService::new(&state);

        service
            .request_password_reset("missing@example.com")
            .unwrap();
    }

    #[test]
    fn an_account_gets_a_limited_number_of_reset_emails() {
        let state = state_with_repo(DieselRepoMock::default());
        let service = RegistrationService::new(&state);
        for name in ["alice", "bob"] {
            service
                .register(registration_request(name, &format!("{name}@example.com")))
                .unwrap();
        }
        let resets = || {
            let repo = state.repo_read();
            let tokens = &repo.inner_repo().email_tokens;
            tokens
                .iter()
                .filter(|t| t.purpose == EmailToken::PURPOSE_RESET_PASSWORD)
                .count() as i64
        };
        for _ in 0..MAX_RESET_EMAILS_PER_HOUR + 2 {
            service.request_password_reset("alice@example.com").unwrap();
        }
        assert_eq!(resets(), MAX_RESET_EMAILS_PER_HOUR);

        service.request_password_reset("bob@example.com").unwrap();
        assert_eq!(resets(), MAX_RESET_EMAILS_PER_HOUR + 1);

        // An hour later none of them counts any more.
        let repo = state.repo_read();
        let alice = repo.get_user_by_email("alice@example.com").unwrap();
        let later = (Utc::now() + Duration::hours(1)).naive_utc();
        let counted = repo
            .count_unexpired_email_tokens(
                alice.unwrap().id,
                EmailToken::PURPOSE_RESET_PASSWORD,
                later,
            )
            .unwrap();
        assert_eq!(counted, 0);
    }

    #[rocket::async_test]
    async fn a_slow_mail_server_does_not_hold_up_the_caller() {
        let (release, wait) = std::sync::mpsc::channel::<()>();
        let (done, finished) = rocket::tokio::sync::oneshot::channel();
        send_in_background("test", move || {
            let result = wait.recv();
            let _ = done.send(());
            result
        });
        // Only reached because the send above did not block.
        release.send(()).unwrap();
        finished.await.unwrap();
    }
}
