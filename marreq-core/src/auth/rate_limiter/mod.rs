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
//! | ≥ `DELAY_THRESHOLD` consecutive failures (per username) | Progressive server-side delay: `2 s × (failures − threshold + 1)`, capped at 30 s |
//! | ≥ `USERNAME_LOCKOUT_THRESHOLD` consecutive failures (per username) | 15-minute account lockout |
//! | ≥ `IP_LOCKOUT_THRESHOLD` consecutive failures (per IP) | 15-minute IP lockout |
//! | Successful login | All counters for username **and** IP are reset |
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

use std::net::IpAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

pub use store::{AttemptRecord, InMemoryRateLimitStore, RateLimitStore, Scope};

// ---------------------------------------------------------------------------
// Policy constants
// ---------------------------------------------------------------------------

/// Consecutive failures (per username) before a progressive delay begins.
const DELAY_THRESHOLD: u32 = 3;
/// Base seconds added per extra failure above the threshold.
const DELAY_BASE_SECS: u64 = 2;
/// Maximum delay imposed on a single attempt in seconds.
const MAX_DELAY_SECS: u64 = 30;
/// Consecutive per-username failures that trigger an account lockout.
const USERNAME_LOCKOUT_THRESHOLD: u32 = 10;
/// Consecutive per-IP failures that trigger an IP-level lockout.
const IP_LOCKOUT_THRESHOLD: u32 = 20;
/// Lockout duration in seconds (15 minutes).
const LOCKOUT_DURATION_SECS: u64 = 900;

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
        let now = Instant::now();

        // --- Per-IP check (fast path: reject without touching username state) ---
        if let Some(ip_addr) = ip {
            let mut locked_remaining = None;
            self.store.with_record(Scope::Ip(ip_addr), &mut |rec| {
                if let Some(locked_until) = rec.locked_until {
                    if locked_until > now {
                        locked_remaining = Some(locked_until - now);
                    } else {
                        // Lock expired – reset so it doesn't keep triggering.
                        *rec = AttemptRecord::default();
                    }
                }
            });
            if let Some(remaining) = locked_remaining {
                return RateLimitOutcome::Locked(remaining);
            }
        }

        // --- Per-username check with progressive delay ---
        let mut delay = Duration::ZERO;
        let mut locked_remaining = None;
        self.store
            .with_record(Scope::Username(username), &mut |rec| {
                if let Some(locked_until) = rec.locked_until {
                    if locked_until > now {
                        locked_remaining = Some(locked_until - now);
                        return;
                    }
                    *rec = AttemptRecord::default();
                }
                if rec.failures >= DELAY_THRESHOLD {
                    let extra = (rec.failures - DELAY_THRESHOLD + 1) as u64;
                    delay = Duration::from_secs((extra * DELAY_BASE_SECS).min(MAX_DELAY_SECS));
                }
            });

        if let Some(remaining) = locked_remaining {
            return RateLimitOutcome::Locked(remaining);
        }

        RateLimitOutcome::Allowed(delay)
    }

    /// Count an attempt for `username` and/or `ip` as a failure, before its
    /// password is checked; [`Self::record_success`] clears it if it succeeds.
    ///
    /// Returns the remaining lock time, and the attempt must be refused, when
    /// other attempts locked the username or IP since [`Self::check`].
    pub fn begin_attempt(&self, username: &str, ip: Option<IpAddr>) -> Result<(), Duration> {
        if let Some(ip_addr) = ip {
            self.count_attempt(Scope::Ip(ip_addr), IP_LOCKOUT_THRESHOLD)?;
        }
        self.count_attempt(Scope::Username(username), USERNAME_LOCKOUT_THRESHOLD)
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

    /// Clear all failure/lockout state for `username` and `ip` after a
    /// successful authentication.
    pub fn record_success(&self, username: &str, ip: Option<IpAddr>) {
        self.store.clear(Scope::Username(username));
        if let Some(ip_addr) = ip {
            self.store.clear(Scope::Ip(ip_addr));
        }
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
            let attempts: Vec<_> = (0..4 * USERNAME_LOCKOUT_THRESHOLD)
                .map(|_| scope.spawn(|| limiter.begin_attempt("alice", None).is_ok()))
                .collect();
            attempts
                .into_iter()
                .map(|attempt| u32::from(attempt.join().unwrap()))
                .sum()
        });
        assert_eq!(started, USERNAME_LOCKOUT_THRESHOLD);
    }

    #[test]
    fn locks_after_username_threshold() {
        let limiter = LoginRateLimiter::new();
        for _ in 0..USERNAME_LOCKOUT_THRESHOLD {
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

    #[test]
    fn locked_duration_is_positive() {
        let limiter = LoginRateLimiter::new();
        for _ in 0..USERNAME_LOCKOUT_THRESHOLD {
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
