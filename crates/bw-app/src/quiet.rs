//! Hosts that answered with `Retry-After`: no job sends them a new request,
//! probe or range, until the time they asked for (FEATURES F-2.3).
//! Requests already running go on.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use bw_core::ports::{AdapterFailure, ClockPort, Retry};

/// The longest hold kept for one reply, so the end stays a valid `Instant`.
const LONGEST_QUIET: Duration = Duration::from_secs(365 * 24 * 60 * 60);

/// When each host's quiet period ends. A period is forgotten once over.
#[derive(Default)]
pub(crate) struct QuietHosts {
    ends: Mutex<HashMap<String, Instant>>,
}

impl QuietHosts {
    /// Holds back new requests to `host` for `after` from `now`. A shorter
    /// hold never ends one in force sooner.
    fn hold(&self, host: &str, now: Instant, after: Duration) {
        let end = now + after.min(LONGEST_QUIET);
        let mut ends = self.ends.lock().expect("quiet hosts lock");
        ends.retain(|_, until| now < *until);
        let until = ends.entry(host.to_owned()).or_insert(end);
        *until = (*until).max(end);
    }

    /// When `host`'s quiet period ends, while one is in force at `now`.
    fn until(&self, host: &str, now: Instant) -> Option<Instant> {
        let mut ends = self.ends.lock().expect("quiet hosts lock");
        ends.retain(|_, until| now < *until);
        ends.get(host).copied()
    }
}

/// One host's quiet period, as the jobs of that host see it.
#[derive(Clone)]
pub(crate) struct HostQuiet {
    hosts: Arc<QuietHosts>,
    host: String,
}

impl HostQuiet {
    pub fn new(hosts: Arc<QuietHosts>, host: &str) -> Self {
        Self {
            hosts,
            host: host.to_owned(),
        }
    }

    /// Quiets the host when `failure` carries a `Retry-After`.
    pub fn hold_back(&self, failure: &AdapterFailure, now: Instant) {
        if let Retry::TransientAfter(after) = failure.retry {
            self.hosts.hold(&self.host, now, after);
        }
    }

    pub fn until(&self, now: Instant) -> Option<Instant> {
        self.hosts.until(&self.host, now)
    }

    /// Waits until no quiet period is in force, including one that a later
    /// reply extended meanwhile.
    pub async fn wait(&self, clock: &dyn ClockPort) {
        while let Some(until) = self.until(clock.now()) {
            clock.sleep(until.saturating_duration_since(clock.now())).await;
        }
    }
}
