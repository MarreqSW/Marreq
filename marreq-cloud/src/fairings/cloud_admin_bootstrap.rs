// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Marreq

//! Cloud-only Rocket fairing that ensures the configured site administrator
//! exists and is flagged as `is_admin = true` and `email_verified = true`.
//!
//! Anyone can register any address, so an account with the administrator's
//! address is not proof that the administrator made it. An account that never
//! verified the address is never promoted with the password it was registered
//! with; see [`ensure_site_admin`].

use rocket::fairing::{self, Fairing, Info, Kind};
use rocket::{Build, Rocket};

use marreq_core::app::AppState;
use marreq_core::auth::password::hash_password;
use marreq_core::models::{NewUser, UpdateUser, User};
use marreq_core::repository::errors::RepoError;
use marreq_core::repository::{SessionRepository, UserRepository};

/// The configured administrator address (`MARREQ_SITE_ADMIN_EMAIL`), normalized.
/// Public registration refuses it.
pub fn site_admin_email() -> Option<String> {
    std::env::var("MARREQ_SITE_ADMIN_EMAIL")
        .ok()
        .map(|email| email.trim().to_lowercase())
        .filter(|email| !email.is_empty())
}

#[derive(Debug, PartialEq, Eq)]
enum Outcome {
    /// The account is an administrator already.
    Unchanged,
    Created,
    /// An account with a verified address became administrator.
    Promoted,
    /// An account with an unverified address became administrator with the
    /// bootstrap password instead of its own.
    TakenOver,
    /// There is no usable account and no bootstrap password to set one up.
    NeedsPassword,
}

pub struct CloudAdminBootstrapFairing;

#[rocket::async_trait]
impl Fairing for CloudAdminBootstrapFairing {
    fn info(&self) -> Info {
        Info {
            name: "Cloud site-admin bootstrap",
            kind: Kind::Ignite,
        }
    }

    async fn on_ignite(&self, rocket: Rocket<Build>) -> fairing::Result {
        let Some(email) = site_admin_email() else {
            rocket::warn!(
                "Cloud mode: MARREQ_SITE_ADMIN_EMAIL is not set; no site administrator will be bootstrapped."
            );
            return Ok(rocket);
        };
        let state = match rocket.state::<AppState>() {
            Some(s) => s.clone(),
            None => {
                rocket::error!("Cloud admin bootstrap: AppState missing; skipping.");
                return Ok(rocket);
            }
        };
        let password = std::env::var("MARREQ_SITE_ADMIN_BOOTSTRAP_PASSWORD")
            .ok()
            .filter(|password| !password.is_empty());

        let outcome = ensure_site_admin(&mut *state.repo_write(), &email, password.as_deref());
        match outcome {
            Ok(Outcome::Unchanged) => {}
            Ok(Outcome::Created) => {
                rocket::info!("Cloud admin bootstrap: created site admin {email}.")
            }
            Ok(Outcome::Promoted) => {
                rocket::info!(
                    "Cloud admin bootstrap: promoted existing user {email} to site admin."
                )
            }
            Ok(Outcome::TakenOver) => rocket::warn!(
                "Cloud admin bootstrap: an account for {email} existed with an unverified address. It is now the site admin, with MARREQ_SITE_ADMIN_BOOTSTRAP_PASSWORD as its password."
            ),
            Ok(Outcome::NeedsPassword) => rocket::error!(
                "Cloud admin bootstrap: {email} has no account with a verified address and MARREQ_SITE_ADMIN_BOOTSTRAP_PASSWORD is not set; there is no site admin."
            ),
            Err(e) => rocket::error!("Cloud admin bootstrap: failed to set up {email}: {e}"),
        }
        Ok(rocket)
    }
}

/// Make the account with address `email` the site administrator.
///
/// An account that never verified the address may have been registered by
/// anyone, so it only becomes administrator with the operator's
/// `bootstrap_password`, and without it is left alone.
fn ensure_site_admin<R: UserRepository + SessionRepository>(
    repo: &mut R,
    email: &str,
    bootstrap_password: Option<&str>,
) -> Result<Outcome, RepoError> {
    let hash = |password: &str| {
        hash_password(password)
            .map_err(|e| RepoError::BadInput(format!("password hashing failed: {e}")))
    };
    let Some(existing) = repo.get_user_by_email(email)? else {
        let Some(password) = bootstrap_password else {
            return Ok(Outcome::NeedsPassword);
        };
        let new_user = NewUser {
            id: None,
            username: free_username(repo, email)?,
            name: "Site Administrator".into(),
            email: email.to_owned(),
            password_hash: Some(hash(password)?),
            is_admin: true,
            email_verified: Some(true),
        };
        repo.insert_user(&new_user)?;
        return Ok(Outcome::Created);
    };

    if existing.is_admin {
        // Registration cannot create administrators.
        if !existing.email_verified {
            repo.set_user_email_verified(existing.id, true)?;
        }
        return Ok(Outcome::Unchanged);
    }
    if existing.email_verified {
        promote(repo, &existing)?;
        return Ok(Outcome::Promoted);
    }
    let Some(password) = bootstrap_password else {
        return Ok(Outcome::NeedsPassword);
    };
    // The unknown password goes first: if a later step fails, it is gone.
    repo.update_user_password(existing.id, &hash(password)?)?;
    repo.delete_user_sessions(existing.id)?;
    repo.set_user_email_verified(existing.id, true)?;
    promote(repo, &existing)?;
    Ok(Outcome::TakenOver)
}

/// Leaves the password alone: `user` may have been read before it was replaced.
fn promote<R: UserRepository>(repo: &mut R, user: &User) -> Result<(), RepoError> {
    let promoted = repo.update_user_without_password(&UpdateUser {
        id: Some(user.id),
        username: user.username.clone(),
        name: user.name.clone(),
        email: user.email.clone(),
        is_admin: true,
    })?;
    if promoted {
        Ok(())
    } else {
        Err(RepoError::NotFound)
    }
}

/// The local part of `email`, numbered if someone already took that username.
fn free_username<R: UserRepository>(repo: &R, email: &str) -> Result<String, RepoError> {
    let stem = email.split('@').next().unwrap_or("admin");
    for n in 1..100 {
        let candidate = if n == 1 {
            stem.to_owned()
        } else {
            format!("{stem}-{n}")
        };
        if repo.get_user_by_username(&candidate)?.is_none() {
            return Ok(candidate);
        }
    }
    Err(RepoError::Duplicate("no free username".into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use marreq_core::auth::csrf::generate_csrf_token as random_password;
    use marreq_core::auth::password::verify_password;
    use marreq_core::repository::diesel_repo_mock::DieselRepoMock;

    const EMAIL: &str = "admin@example.com";

    fn register(repo: &mut DieselRepoMock, email: &str, password: &str, verified: bool) -> i32 {
        repo.insert_user(&NewUser {
            id: None,
            username: "admin".into(),
            name: "Someone".into(),
            email: email.into(),
            password_hash: Some(hash_password(password).unwrap()),
            is_admin: false,
            email_verified: Some(verified),
        })
        .unwrap()
    }

    fn accepts(user: &User, password: &str) -> bool {
        verify_password(password, user.password_hash.as_deref().unwrap()).unwrap()
    }

    #[test]
    fn an_unverified_account_is_not_promoted_with_its_own_password() {
        let (theirs, bootstrap) = (random_password(), random_password());
        let mut repo = DieselRepoMock::default();
        let id = register(&mut repo, EMAIL, &theirs, false);

        assert_eq!(
            ensure_site_admin(&mut repo, EMAIL, None).unwrap(),
            Outcome::NeedsPassword
        );
        let user = repo.get_user_by_id(id).unwrap();
        assert!(!user.is_admin && !user.email_verified);

        assert_eq!(
            ensure_site_admin(&mut repo, EMAIL, Some(&bootstrap)).unwrap(),
            Outcome::TakenOver
        );
        let user = repo.get_user_by_id(id).unwrap();
        assert!(user.is_admin && user.email_verified);
        assert!(accepts(&user, &bootstrap) && !accepts(&user, &theirs));

        // The next start leaves the administrator's password alone.
        assert_eq!(
            ensure_site_admin(&mut repo, EMAIL, Some(&random_password())).unwrap(),
            Outcome::Unchanged
        );
        assert!(accepts(&repo.get_user_by_id(id).unwrap(), &bootstrap));
    }

    #[test]
    fn a_verified_account_is_promoted_and_keeps_its_password() {
        let own = random_password();
        let mut repo = DieselRepoMock::default();
        let id = register(&mut repo, EMAIL, &own, true);
        assert_eq!(
            ensure_site_admin(&mut repo, EMAIL, Some(&random_password())).unwrap(),
            Outcome::Promoted
        );
        let user = repo.get_user_by_id(id).unwrap();
        assert!(user.is_admin && accepts(&user, &own));
    }

    #[test]
    fn a_taken_username_does_not_prevent_the_bootstrap() {
        let mut repo = DieselRepoMock::default();
        let other = register(&mut repo, "other@example.com", &random_password(), true);
        assert_eq!(
            ensure_site_admin(&mut repo, EMAIL, Some(&random_password())).unwrap(),
            Outcome::Created
        );
        let admin = repo.get_user_by_email(EMAIL).unwrap().unwrap();
        assert_eq!(admin.username, "admin-2");
        assert!(admin.is_admin);
        assert!(!repo.get_user_by_id(other).unwrap().is_admin);
    }
}
