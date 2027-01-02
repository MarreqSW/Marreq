// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Marreq

//! Brute-force and credential-stuffing protection for the login endpoint
//! (ASVS V2.2.1 / V6.3.1).
//!
//! [`LoginRateLimiter`] is registered as Rocket managed state and consulted by
//! the `POST /login` handler **before** any credential lookup.
//!
//! ## Architecture
//!
//! The limiter is split into two layers:
//!
//! * [`store::RateLimitStore`] — a small storage trait that owns per-subject
//!   `(failures, locked_until)` records and provides atomic read-modify-write
//!   access through [`store::RateLimitStore::with_record`].
//! * [`LoginRateLimiter`] — the policy layer that knows about thresholds and
//!   delays.  It holds an [`Arc<dyn RateLimitStore>`] and is therefore
//!   trivially swappable in tests or when running behind an HA proxy.
//!
//! Two stores exist: [`postgres::PostgresRateLimitStore`] (the server
//! default, shared by every replica; issue #286) and
//! [`store::InMemoryRateLimitStore`] (process-local, `MARREQ_RATE_LIMIT_STORE=memory`
//! and tests). The store is chosen at startup and plugged in via
//! [`LoginRateLimiter::with_store`] without touching the login handler.
//!
//! ## Policy
//!
//! | Trigger | Action |
//! |---|---|
//! | ≥ `DELAY_THRESHOLD` failures (username from one address) | Progressive server-side delay: `2 s × (failures − threshold + 1)`, capped at 30 s |
//! | ≥ `LOCKOUT_THRESHOLD` failures (username from one address) | 15-minute lockout of that username from that address |
//! | ≥ `IP_LOCKOUT_THRESHOLD` failures (per address) | 15-minute lockout of the address |
//! | ≥ `USERNAME_LOCKOUT_THRESHOLD` failures (username from all addresses) | 15-minute account lockout |
//! | Successful login | The failures of that username are forgotten, also in the count of its address |
//!
//! The first lockout depends on the address so that a stranger who knows a
//! username cannot keep its owner out; the account lockout only answers an
//! attack from many addresses. A success leaves the failures of *other*
//! usernames in the count of the address, or anyone with an account could
//! reset it between guesses. Without a client address, the username alone has
//! the delay and the first lockout.
//!
//! An address is an IPv4 address or an IPv6 /64 ([`client_network`]).
//!
//! The limiter never sleeps and its store may block on the database. The login
//! handler calls it through `spawn_blocking` and waits out the delay with an
//! async sleep: Rocket runs handlers on its few async workers, so a blocking
//! wait there would stop the whole server.
//!
//! An attempt takes two steps: [`LoginRateLimiter::check`] gives the delay, and
//! [`LoginRateLimiter::begin_attempt`] counts the attempt as a failure *before*
//! the password is checked. Parallel attempts therefore cannot all pass on the
//! same old counter. A success clears the counters again.

pub mod config;
pub mod postgres;
pub mod store;

use std::net::{IpAddr, Ipv6Addr};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub use store::{AttemptRecord, InMemoryRateLimitStore, RateLimitStore, Scope};

// ---------------------------------------------------------------------------
// Policy constants
// ---------------------------------------------------------------------------

/// Failures of a username from one address before a progressive delay begins.
const DELAY_THRESHOLD: u32 = 3;
/// Base seconds added per extra failure above the threshold.
const DELAY_BASE_SECS: u64 = 2;
/// Maximum delay imposed on a single attempt in seconds.
const MAX_DELAY_SECS: u64 = 30;
/// Failures of a username from one address that lock it from that address.
const LOCKOUT_THRESHOLD: u32 = 10;
/// Failures of a username from all addresses that lock the account. One
/// address stops at [`LOCKOUT_THRESHOLD`], so this takes ten of them at once.
const USERNAME_LOCKOUT_THRESHOLD: u32 = 100;
/// Failures from one address that lock the address.
const IP_LOCKOUT_THRESHOLD: u32 = 20;
/// Lockout duration in seconds (15 minutes).
const LOCKOUT_DURATION_SECS: u64 = 900;

/// The subscriber behind a client address: one IPv6 subscriber has at least a
/// /64 to pick addresses from.
pub fn client_network(ip: IpAddr) -> IpAddr {
    match ip.to_canonical() {
        IpAddr::V6(v6) => Ipv6Addr::from_bits(v6.to_bits() & !u128::from(u64::MAX)).into(),
        v4 => v4,
    }
}

/// The scope that carries the delay and the first lockout of a username.
fn login_scope(username: &str, ip: Option<IpAddr>) -> Scope<'_> {
    match ip {
        Some(ip) => Scope::UsernameFrom(username, ip),
        None => Scope::Username(username),
    }
}

// ---------------------------------------------------------------------------
// Public types
// ---------------------------------------------------------------------------

/// Outcome returned by [`LoginRateLimiter::check`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RateLimitOutcome {
    /// The attempt may proceed after the caller has waited this long (zero
    /// below the delay threshold).
    Allowed(Duration),
    /// The subject is locked out.  The inner `Duration` is the approximate
    /// remaining lock time (useful for user-facing messages).
    Locked(Duration),
}

/// Rocket managed state that enforces brute-force protections on login.
///
/// The limiter is a thin policy wrapper around a [`RateLimitStore`].  Use
/// [`LoginRateLimiter::new`] for the in-memory default, or
/// [`LoginRateLimiter::with_store`] to plug in a custom backend (e.g. a
/// future Postgres-backed store for HA deployments).  Clones share the store.
#[derive(Clone)]
pub struct LoginRateLimiter {
    store: Arc<dyn RateLimitStore>,
}

impl LoginRateLimiter {
    /// Create a new limiter backed by [`InMemoryRateLimitStore`].
    pub fn new() -> Self {
        Self::with_store(Arc::new(InMemoryRateLimitStore::new()))
    }

    /// Create a new limiter backed by a custom store.
    pub fn with_store(store: Arc<dyn RateLimitStore>) -> Self {
        Self { store }
    }

    /// Check whether a login attempt is allowed, and how long it must wait first
    /// under the progressive-delay policy.
    ///
    /// Returns [`RateLimitOutcome::Locked`] when the username or IP is in a
    /// lockout period.
    pub fn check(&self, username: &str, ip: Option<IpAddr>) -> RateLimitOutcome {
        let ip = ip.map(client_network);
        // The address and the account first: they only have a lockout.
        let locks = ip.map(|ip| [Scope::Ip(ip), Scope::Username(username)]);
        for scope in locks.into_iter().flatten() {
            if let Err(remaining) = self.failures(scope) {
                return RateLimitOutcome::Locked(remaining);
            }
        }
        match self.failures(login_scope(username, ip)) {
            Err(remaining) => RateLimitOutcome::Locked(remaining),
            Ok(failures) if failures >= DELAY_THRESHOLD => {
                let extra = u64::from(failures - DELAY_THRESHOLD + 1);
                let delay = (extra * DELAY_BASE_SECS).min(MAX_DELAY_SECS);
                RateLimitOutcome::Allowed(Duration::from_secs(delay))
            }
            Ok(_) => RateLimitOutcome::Allowed(Duration::ZERO),
        }
    }

    /// The failures counted for `scope`; an error with the remaining time if it
    /// is locked. An expired lock is removed with its failures.
    fn failures(&self, scope: Scope<'_>) -> Result<u32, Duration> {
        let now = Instant::now();
        let mut result = Ok(0);
        self.store.with_record(scope, &mut |rec| {
            result = match rec.locked_until {
                Some(until) if until > now => Err(until - now),
                Some(_) => {
                    *rec = AttemptRecord::default();
                    Ok(0)
                }
                None => Ok(rec.failures),
            };
        });
        result
    }

    /// Count an attempt for `username` and/or `ip` as a failure, before its
    /// password is checked; [`Self::record_success`] clears it if it succeeds.
    ///
    /// Returns the remaining lock time, and the attempt must be refused, when
    /// other attempts locked the username or IP since [`Self::check`].
    pub fn begin_attempt(&self, username: &str, ip: Option<IpAddr>) -> Result<(), Duration> {
        let ip = ip.map(client_network);
        if let Some(ip) = ip {
            self.count_attempt(Scope::Ip(ip), IP_LOCKOUT_THRESHOLD)?;
        }
        self.count_attempt(login_scope(username, ip), LOCKOUT_THRESHOLD)?;
        if ip.is_some() {
            self.count_attempt(Scope::Username(username), USERNAME_LOCKOUT_THRESHOLD)?;
        }
        Ok(())
    }

    /// Count one failure for `scope`, locking it at `threshold`; an error with
    /// the remaining time if it is already locked.
    fn count_attempt(&self, scope: Scope<'_>, threshold: u32) -> Result<(), Duration> {
        let now = Instant::now();
        let mut locked_remaining = None;
        self.store.with_record(scope, &mut |rec| {
            locked_remaining = None;
            if let Some(locked_until) = rec.locked_until {
                if locked_until > now {
                    locked_remaining = Some(locked_until - now);
                    return;
                }
                *rec = AttemptRecord::default();
            }
            rec.failures += 1;
            if rec.failures >= threshold {
                rec.locked_until = Some(now + Duration::from_secs(LOCKOUT_DURATION_SECS));
            }
        });
        locked_remaining.map_or(Ok(()), Err)
    }

    /// Forget the failures of `username` after a correct password, this attempt
    /// included. The address keeps the failures of other usernames.
    pub fn record_success(&self, username: &str, ip: Option<IpAddr>) {
        self.store.clear(Scope::Username(username));
        let Some(ip) = ip.map(client_network) else {
            return;
        };
        let mut forgiven = 0;
        self.store
            .with_record(Scope::UsernameFrom(username, ip), &mut |rec| {
                forgiven = std::mem::take(rec).failures;
            });
        self.store.with_record(Scope::Ip(ip), &mut |rec| {
            rec.failures = rec.failures.saturating_sub(forgiven);
            if rec.failures < IP_LOCKOUT_THRESHOLD {
                rec.locked_until = None;
            }
        });
    }
}

impl Default for LoginRateLimiter {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// Unit tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allows_first_attempt() {
        let limiter = LoginRateLimiter::new();
        let result = limiter.check("alice", None);
        assert!(matches!(result, RateLimitOutcome::Allowed(delay) if delay.is_zero()));
    }

    #[test]
    fn allows_attempts_below_delay_threshold() {
        let limiter = LoginRateLimiter::new();
        for _ in 0..DELAY_THRESHOLD - 1 {
            let _ = limiter.begin_attempt("alice", None);
        }
        let result = limiter.check("alice", None);
        assert!(matches!(result, RateLimitOutcome::Allowed(delay) if delay.is_zero()));
    }

    #[test]
    fn delay_grows_from_the_threshold_without_blocking() {
        let limiter = LoginRateLimiter::new();
        let started = Instant::now();
        for _ in 0..DELAY_THRESHOLD {
            limiter.begin_attempt("alice", None).unwrap();
        }
        assert_eq!(
            limiter.check("alice", None),
            RateLimitOutcome::Allowed(Duration::from_secs(DELAY_BASE_SECS))
        );
        limiter.begin_attempt("alice", None).unwrap();
        assert_eq!(
            limiter.check("alice", None),
            RateLimitOutcome::Allowed(Duration::from_secs(2 * DELAY_BASE_SECS))
        );
        assert!(started.elapsed() < Duration::from_secs(DELAY_BASE_SECS));
    }

    /// Attempts that all passed `check` before any of them failed.
    #[test]
    fn parallel_attempts_cannot_exceed_the_lockout_threshold() {
        let limiter = LoginRateLimiter::new();
        let started: u32 = std::thread::scope(|scope| {
            let attempts: Vec<_> = (0..4 * LOCKOUT_THRESHOLD)
                .map(|_| scope.spawn(|| limiter.begin_attempt("alice", None).is_ok()))
                .collect();
            attempts
                .into_iter()
                .map(|attempt| u32::from(attempt.join().unwrap()))
                .sum()
        });
        assert_eq!(started, LOCKOUT_THRESHOLD);
    }

    #[test]
    fn locks_after_username_threshold() {
        let limiter = LoginRateLimiter::new();
        for _ in 0..LOCKOUT_THRESHOLD {
            let _ = limiter.begin_attempt("alice", None);
        }
        let result = limiter.check("alice", None);
        assert!(matches!(result, RateLimitOutcome::Locked(_)));
    }

    #[test]
    fn success_clears_username_failures() {
        let limiter = LoginRateLimiter::new();
        for _ in 0..5 {
            let _ = limiter.begin_attempt("alice", None);
        }
        limiter.record_success("alice", None);
        let result = limiter.check("alice", None);
        assert!(matches!(result, RateLimitOutcome::Allowed(delay) if delay.is_zero()));
    }

    #[test]
    fn ip_lockout_after_threshold() {
        let limiter = LoginRateLimiter::new();
        let ip: IpAddr = "192.168.1.1".parse().unwrap();
        for i in 0..IP_LOCKOUT_THRESHOLD {
            let _ = limiter.begin_attempt(&format!("user{}", i), Some(ip));
        }
        // Different username – should still be blocked at IP level.
        let result = limiter.check("new_user", Some(ip));
        assert!(matches!(result, RateLimitOutcome::Locked(_)));
    }

    #[test]
    fn success_clears_ip_failures() {
        let limiter = LoginRateLimiter::new();
        let ip: IpAddr = "10.0.0.1".parse().unwrap();
        for _ in 0..5 {
            let _ = limiter.begin_attempt("alice", Some(ip));
        }
        limiter.record_success("alice", Some(ip));
        let result = limiter.check("alice", Some(ip));
        assert!(matches!(result, RateLimitOutcome::Allowed(delay) if delay.is_zero()));
    }

    fn ip(text: &str) -> IpAddr {
        text.parse().unwrap()
    }

    fn is_locked(limiter: &LoginRateLimiter, username: &str, address: &str) -> bool {
        matches!(
            limiter.check(username, Some(ip(address))),
            RateLimitOutcome::Locked(_)
        )
    }

    #[test]
    fn a_stranger_cannot_lock_or_delay_the_owner() {
        let limiter = LoginRateLimiter::new();
        for _ in 0..LOCKOUT_THRESHOLD {
            let _ = limiter.begin_attempt("alice", Some(ip("192.0.2.1")));
        }
        assert!(is_locked(&limiter, "alice", "192.0.2.1"));
        assert_eq!(
            limiter.check("alice", Some(ip("198.51.100.7"))),
            RateLimitOutcome::Allowed(Duration::ZERO)
        );
    }

    #[test]
    fn many_addresses_together_lock_the_account() {
        let limiter = LoginRateLimiter::new();
        let mut started = 0;
        for i in 0..2 * USERNAME_LOCKOUT_THRESHOLD {
            let address = ip(&format!("192.0.2.{}", i / 5));
            started += u32::from(limiter.begin_attempt("alice", Some(address)).is_ok());
        }
        assert_eq!(started, USERNAME_LOCKOUT_THRESHOLD);
        assert!(is_locked(&limiter, "alice", "198.51.100.7"));
        assert!(!is_locked(&limiter, "bob", "198.51.100.7"));
    }

    #[test]
    fn signing_in_to_an_own_account_keeps_the_guesses_against_others() {
        let limiter = LoginRateLimiter::new();
        let address = Some(ip("192.0.2.1"));
        let mut guesses = 0;
        for i in 0..3 * IP_LOCKOUT_THRESHOLD {
            guesses += u32::from(limiter.begin_attempt(&format!("user{i}"), address).is_ok());
            if limiter.begin_attempt("mallory", address).is_ok() {
                limiter.record_success("mallory", address);
            }
        }
        assert_eq!(guesses, IP_LOCKOUT_THRESHOLD);
        assert!(is_locked(&limiter, "someone", "192.0.2.1"));
    }

    /// People behind one address who mistype and then sign in do not add up.
    #[test]
    fn a_success_takes_back_the_own_failures_of_the_address() {
        let limiter = LoginRateLimiter::new();
        let address = Some(ip("192.0.2.1"));
        for i in 0..IP_LOCKOUT_THRESHOLD {
            let username = format!("user{i}");
            for _ in 0..3 {
                limiter.begin_attempt(&username, address).unwrap();
            }
            limiter.record_success(&username, address);
        }
        assert!(!is_locked(&limiter, "someone", "192.0.2.1"));
    }

    /// The attempt that reaches the threshold is the one that succeeds.
    #[test]
    fn a_success_removes_the_lock_its_own_attempt_set() {
        let limiter = LoginRateLimiter::new();
        let address = Some(ip("192.0.2.1"));
        for i in 1..IP_LOCKOUT_THRESHOLD {
            limiter.begin_attempt(&format!("user{i}"), address).unwrap();
        }
        limiter.begin_attempt("alice", address).unwrap();
        assert!(is_locked(&limiter, "alice", "192.0.2.1"));
        limiter.record_success("alice", address);
        assert!(!is_locked(&limiter, "alice", "192.0.2.1"));
    }

    #[test]
    fn an_ipv6_subscriber_is_one_address() {
        let limiter = LoginRateLimiter::new();
        for i in 0..LOCKOUT_THRESHOLD {
            let _ = limiter.begin_attempt("alice", Some(ip(&format!("2001:db8::{i:x}"))));
        }
        assert!(is_locked(&limiter, "alice", "2001:db8::ffff"));
        assert!(!is_locked(&limiter, "alice", "2001:db8:0:1::1"));
        assert_eq!(client_network(ip("::ffff:192.0.2.1")), ip("192.0.2.1"));
    }

    #[test]
    fn locked_duration_is_positive() {
        let limiter = LoginRateLimiter::new();
        for _ in 0..LOCKOUT_THRESHOLD {
            let _ = limiter.begin_attempt("bob", None);
        }
        match limiter.check("bob", None) {
            RateLimitOutcome::Locked(remaining) => {
                assert!(remaining > Duration::ZERO);
                assert!(remaining <= Duration::from_secs(LOCKOUT_DURATION_SECS));
            }
            RateLimitOutcome::Allowed(_) => panic!("expected lockout"),
        }
    }

    /// Custom store proves the trait seam works end-to-end without relying on
    /// the in-memory default.
    #[test]
    fn limiter_works_with_custom_store() {
        use std::sync::Mutex;

        #[derive(Default)]
        struct CountingStore {
            inner: InMemoryRateLimitStore,
            with_record_calls: Mutex<u32>,
            clear_calls: Mutex<u32>,
        }

        impl RateLimitStore for CountingStore {
            fn with_record(&self, scope: Scope<'_>, f: &mut dyn FnMut(&mut AttemptRecord)) {
                *self.with_record_calls.lock().unwrap() += 1;
                self.inner.with_record(scope, f);
            }
            fn clear(&self, scope: Scope<'_>) {
                *self.clear_calls.lock().unwrap() += 1;
                self.inner.clear(scope);
            }
        }

        let store = Arc::new(CountingStore::default());
        let limiter = LoginRateLimiter::with_store(store.clone());
        let _ = limiter.begin_attempt("alice", None);
        limiter.record_success("alice", None);

        assert!(*store.with_record_calls.lock().unwrap() >= 1);
        assert!(*store.clear_calls.lock().unwrap() >= 1);
    }
}
