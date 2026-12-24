//! Hosts that answered with `Retry-After`: no job sends them a new request,
//! probe or range, until the time they asked for (FEATURES F-2.3).
//! Requests already running go on.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use bw_core::ids::JobId;
use bw_core::ports::{AdapterFailure, ClockPort, Retry};
use tokio::sync::watch;

use crate::retry::Backoff;

/// When each host's quiet period ends. A period is forgotten once over.
#[derive(Default)]
pub(crate) struct QuietHosts {
    ends: Mutex<HashMap<String, Instant>>,
    /// Jobs whose next attempt ignores the quiet period: the user retried them.
    waived: Mutex<HashSet<JobId>>,
    /// Bumped as a reply quiets a host, so a request waiting for a place
    /// there looks again.
    changes: watch::Sender<u64>,
}

impl QuietHosts {
    pub fn waive(&self, job: JobId) {
        self.waived.lock().expect("quiet waivers lock").insert(job);
    }

    /// Whether `job`'s attempt ignores the quiet period; true once per waiver.
    pub fn take_waiver(&self, job: JobId) -> bool {
        self.waived.lock().expect("quiet waivers lock").remove(&job)
    }

    /// Holds back new requests to `host` for `after` from `now`. A shorter
    /// hold never ends one in force sooner.
    fn hold(&self, host: &str, now: Instant, after: Duration) {
        let end = now + after;
        let mut ends = self.ends.lock().expect("quiet hosts lock");
        ends.retain(|_, until| now < *until);
        let until = ends.entry(host.to_owned()).or_insert(end);
        *until = (*until).max(end);
        drop(ends);
        self.changes.send_modify(|count| *count += 1);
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

    /// Quiets the host when `failure` carries a `Retry-After`, for as long
    /// as `backoff` honors one.
    pub fn hold_back(&self, failure: &AdapterFailure, now: Instant, backoff: &Backoff) {
        if let Retry::TransientAfter(after) = failure.retry {
            self.hosts.hold(&self.host, now, backoff.limit_after(after));
        }
    }

    pub fn until(&self, now: Instant) -> Option<Instant> {
        self.hosts.until(&self.host, now)
    }

    /// Returns, with its end, once a quiet period is in force: at once if
    /// one is now, else as a reply quiets the host.
    pub async fn quieted(&self, clock: &dyn ClockPort) -> Instant {
        let mut changes = self.hosts.changes.subscribe();
        loop {
            if let Some(until) = self.until(clock.now()) {
                return until;
            }
            changes.changed().await.expect("the hosts keep their sender");
        }
    }
}
