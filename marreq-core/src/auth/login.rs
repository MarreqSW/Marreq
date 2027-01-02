// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Marreq

use super::errors::AuthError;
use crate::auth::csrf::{generate_csrf_token, set_csrf_cookie};
use crate::auth::set_session_cookie;
use crate::models::*;
use crate::repository::Repository;
use rocket::http::CookieJar;

// --------------------------------
// API
// --------------------------------

/// Finish a password login for a user whose password [`verify_login_password`]
/// accepted. The password is checked without holding the repository, so the
/// account is read again: a password changed (or an account removed) meanwhile
/// must not get a session.
pub fn complete_password_login<R: Repository>(
    repo: &mut R,
    verified: &User,
    cookies: &CookieJar<'_>,
    user_agent: Option<String>,
    ip_addr: Option<String>,
) -> Result<User, AuthError> {
    let user = unchanged_login_user(&*repo, verified)?;
    complete_login(repo, user, "password", cookies, user_agent, ip_addr)
}

fn unchanged_login_user<R: Repository>(repo: &R, verified: &User) -> Result<User, AuthError> {
    find_login_user(repo, &verified.username)?
        .filter(|user| user.id == verified.id && user.password_hash == verified.password_hash)
        .ok_or(AuthError::InvalidCredentials)
}

/// Finish every human browser login in one place. Password and federated
/// adapters must call this after authenticating an identity, so session
/// rotation, CSRF rotation and audit semantics cannot drift between methods.
pub fn complete_login<R: Repository>(
    repo: &mut R,
    user: User,
    authentication_method: &str,
    cookies: &CookieJar<'_>,
    user_agent: Option<String>,
    ip_addr: Option<String>,
) -> Result<User, AuthError> {
    // Cloud mode: refuse login until the user has confirmed their email.
    if crate::deployment::current().requires_email_verification() && !user.email_verified {
        return Err(AuthError::EmailNotVerified);
    }

    repo.update_user_last_login(user.id, chrono::Utc::now().naive_utc())?;

    // Rotate any pre-existing authenticated session before issuing a new one.
    crate::auth::clear_session_cookie(cookies, repo);
    let audit_user_agent = user_agent.clone();
    let audit_ip_addr = ip_addr.clone();
    set_session_cookie(cookies, repo, user.id, user_agent, ip_addr)?;

    // Mint a fresh CSRF token on every login so that pre-login tokens are
    // invalidated (CSRF token rotation – mitigates session-fixation variants).
    set_csrf_cookie(cookies, generate_csrf_token());

    // Log the login - don't fail auth if logging fails
    let log = NewLog {
        user_id: user.id,
        action_type: "LOGIN".to_string(),
        entity_type: "User".to_string(),
        project_id: None,
        entity_id: Some(user.id),
        old_values: None,
        new_values: Some(
            serde_json::json!({ "authentication_method": authentication_method }).to_string(),
        ),
        description: Some(format!("User logged in using {authentication_method}")),
        ip_address: audit_ip_addr,
        user_agent: audit_user_agent,
    };
    let _ = repo.insert_log(&log);

    Ok(user)
}

/// Canonical account identifier used by credential lookup and rate limiting.
pub fn canonicalize_username(username: &str) -> String {
    username.trim().to_lowercase()
}

/// The account a login names, if it exists.
pub fn find_login_user<R: Repository>(repo: &R, username: &str) -> Result<Option<User>, AuthError> {
    // Normalise before lookup so "Alice" and "alice" resolve to the same account.
    repo.get_user_by_username(&canonicalize_username(username))
        .map_err(|e| AuthError::Db(e.to_string()))
}

/// Hash of a random value, checked when there is no password to check.
static NO_PASSWORD_HASH: std::sync::LazyLock<Option<String>> =
    std::sync::LazyLock::new(|| super::hash_password(&generate_csrf_token()).ok());

/// Check a login password. Deliberately slow (Argon2): call it off the async
/// workers and without holding the repository lock. An account that does not
/// exist or has no password takes as long as a wrong password, so the time
/// does not tell which usernames exist.
pub fn verify_login_password(user: Option<User>, password: &str) -> Result<User, AuthError> {
    let Some((user, password_hash)) = user.and_then(|user| {
        let password_hash = user.password_hash.clone()?;
        Some((user, password_hash))
    }) else {
        if let Some(hash) = NO_PASSWORD_HASH.as_deref() {
            let _ = super::verify_password(password, hash);
        }
        return Err(AuthError::InvalidCredentials);
    };
    match super::verify_password(password, &password_hash) {
        Ok(true) => Ok(user),
        Ok(false) => Err(AuthError::InvalidCredentials),
        Err(e) => Err(AuthError::Verify(e.to_string())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::hash_password;
    use crate::repository::diesel_repo_mock::DieselRepoMock;

    fn authenticate_user(
        repo: &DieselRepoMock,
        username: &str,
        password: &str,
    ) -> Result<User, AuthError> {
        verify_login_password(find_login_user(repo, username)?, password)
    }

    #[test]
    fn a_password_changed_during_the_check_gets_no_session() {
        // Any random value does as a password here.
        let password = generate_csrf_token();
        let old = hash_password(&password).unwrap();
        let mut repo = DieselRepoMock::with_users([DieselRepoMock::make_user(1, "alice", &old)]);
        let verified = authenticate_user(&repo, "alice", &password).unwrap();
        assert!(unchanged_login_user(&repo, &verified).is_ok());

        repo.users.get_mut(&1).unwrap().password_hash =
            Some(hash_password(&generate_csrf_token()).unwrap());
        assert!(matches!(
            unchanged_login_user(&repo, &verified),
            Err(AuthError::InvalidCredentials)
        ));

        repo.users.clear();
        assert!(matches!(
            unchanged_login_user(&repo, &verified),
            Err(AuthError::InvalidCredentials)
        ));
    }

    // ---------- authenticate_user tests ----------

    #[test]
    fn auth_ok_when_password_matches() {
        let pwd: String = hash_password("secret").unwrap();
        let repo = DieselRepoMock::with_users([DieselRepoMock::make_user(1, "alice", &pwd)]);
        let got = authenticate_user(&repo, "alice", "secret");
        assert!(got.is_ok());
        let user = got.unwrap();
        assert_eq!(user.username, "alice");
    }

    #[test]
    fn password_whitespace_is_preserved() {
        let pwd = hash_password("  secret  ").unwrap();
        let repo = DieselRepoMock::with_users([DieselRepoMock::make_user(1, "alice", &pwd)]);

        assert!(authenticate_user(&repo, "alice", "  secret  ").is_ok());
        assert!(matches!(
            authenticate_user(&repo, "alice", "secret"),
            Err(AuthError::InvalidCredentials)
        ));
    }

    #[test]
    fn username_canonicalization_matches_lookup_identity() {
        assert_eq!(canonicalize_username("  Alice  "), "alice");
    }

    #[test]
    fn auth_err_when_password_mismatch() {
        let pwd = hash_password("secret").unwrap();
        let repo = DieselRepoMock::with_users([DieselRepoMock::make_user(1, "alice", &pwd)]);
        let got = authenticate_user(&repo, "alice", "wrong");
        assert!(got.is_err());
        match got {
            Err(AuthError::InvalidCredentials) => (),
            _ => panic!("Expected InvalidCredentials error"),
        }
    }

    #[test]
    fn auth_err_when_user_not_found() {
        let repo = DieselRepoMock::with_users([]);
        let got = authenticate_user(&repo, "ghost", "anything");
        assert!(got.is_err());
        match got {
            Err(AuthError::InvalidCredentials) => (),
            _ => panic!("Expected InvalidCredentials error"),
        }
    }

    #[test]
    fn external_only_user_cannot_use_password_login() {
        let mut user = DieselRepoMock::make_user(1, "external", "unused");
        user.password_hash = None;
        let repo = DieselRepoMock::with_users([user]);
        assert!(matches!(
            authenticate_user(&repo, "external", "anything"),
            Err(AuthError::InvalidCredentials)
        ));
    }

    /// The response time must not tell which usernames exist.
    #[test]
    fn a_login_without_a_password_to_check_takes_as_long() {
        let hash = hash_password(&generate_csrf_token()).unwrap();
        let alice = DieselRepoMock::make_user(1, "alice", &hash);
        let mut external = alice.clone();
        external.password_hash = None;
        let wrong = generate_csrf_token();
        // The fastest of a few runs, as other tests share the machine.
        let time = |user: Option<User>| {
            (0..5)
                .map(|_| {
                    let started = std::time::Instant::now();
                    assert!(verify_login_password(user.clone(), &wrong).is_err());
                    started.elapsed()
                })
                .min()
                .unwrap()
        };
        let existing = time(Some(alice));
        for user in [None, Some(external)] {
            let missing = time(user);
            // Without a check it takes microseconds; a busy machine, at most a few times more.
            assert!(missing > existing / 20, "{missing:?} vs. {existing:?}");
        }
    }

    #[test]
    fn returns_err_on_repo_error() {
        let repo = DieselRepoMock::with_error();
        let err = authenticate_user(&repo, "alice", "secret");
        assert!(err.is_err());
        match err {
            Err(AuthError::Db(_)) => (),
            _ => panic!("Expected Db error"),
        }
    }

    #[test]
    fn returns_err_when_verifier_fails() {
        // stored "ERR" triggers verifier error in our stub
        let repo = DieselRepoMock::with_users([DieselRepoMock::make_user(1, "alice", "ERR")]);
        let err = authenticate_user(&repo, "alice", "doesnt_matter");
        assert!(err.is_err());
        match err {
            Err(AuthError::Verify(_)) => (),
            _ => panic!("Expected Verify error"),
        }
    }
}
