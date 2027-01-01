// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Marreq

//! Requests per client address and hour, for the public account endpoints.
//!
//! The counters belong to this process: with several replicas an address gets
//! the limit on each. The limit on reset emails per account does not depend on
//! this, it is counted in the database.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv6Addr};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const WINDOW: Duration = Duration::from_secs(3600);

pub struct HourlyIpLimiter {
    max: usize,
    /// When the requests of the last hour came, and when to drop old addresses.
    state: Mutex<(HashMap<IpAddr, Vec<Instant>>, Instant)>,
}

impl HourlyIpLimiter {
    pub fn new(max: usize) -> Self {
        Self {
            max,
            state: Mutex::new((HashMap::new(), Instant::now() + WINDOW)),
        }
    }

    /// Count a request from `ip`; `false` if it is over the limit.
    pub fn allow(&self, ip: IpAddr) -> bool {
        self.allow_at(ip, Instant::now())
    }

    fn allow_at(&self, ip: IpAddr, now: Instant) -> bool {
        let recent = |at: &Instant| now.saturating_duration_since(*at) < WINDOW;
        let mut state = self.state.lock().unwrap_or_else(|p| p.into_inner());
        let (requests, next_cleanup) = &mut *state;
        if now >= *next_cleanup {
            requests.retain(|_, times| times.iter().any(recent));
            *next_cleanup = now + WINDOW;
        }
        let times = requests.entry(subscriber(ip)).or_default();
        times.retain(recent);
        if times.len() >= self.max {
            return false;
        }
        times.push(now);
        true
    }
}

/// One IPv6 subscriber has at least a /64 to pick addresses from.
fn subscriber(ip: IpAddr) -> IpAddr {
    match ip.to_canonical() {
        IpAddr::V6(v6) => Ipv6Addr::from_bits(v6.to_bits() & !u128::from(u64::MAX)).into(),
        v4 => v4,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(text: &str) -> IpAddr {
        text.parse().unwrap()
    }

    #[test]
    fn an_address_is_limited_for_an_hour() {
        let limiter = HourlyIpLimiter::new(2);
        let start = Instant::now();
        assert!(limiter.allow_at(ip("192.0.2.1"), start));
        assert!(limiter.allow_at(ip("192.0.2.1"), start));
        assert!(!limiter.allow_at(ip("192.0.2.1"), start));
        assert!(!limiter.allow_at(ip("::ffff:192.0.2.1"), start));
        assert!(limiter.allow_at(ip("192.0.2.2"), start));

        let later = start + WINDOW + Duration::from_secs(1);
        assert!(limiter.allow_at(ip("192.0.2.1"), later));
        let addresses = limiter.state.lock().unwrap().0.len();
        assert_eq!(
            addresses, 1,
            "addresses without recent requests are dropped"
        );
    }

    #[test]
    fn an_ipv6_network_counts_as_one_address() {
        let limiter = HourlyIpLimiter::new(1);
        let now = Instant::now();
        assert!(limiter.allow_at(ip("2001:db8:0:1::1"), now));
        assert!(!limiter.allow_at(ip("2001:db8:0:1:ffff::2"), now));
        assert!(limiter.allow_at(ip("2001:db8:0:2::1"), now));
    }
}
