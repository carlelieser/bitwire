use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::retry::Backoff;
use crate::version::Version;
use bw_core::ids::JobId;
use bw_core::ports::{AdapterFailure, ClockPort, Retry};

#[derive(Default)]
pub(crate) struct QuietHosts {
    ends: Mutex<HashMap<String, Instant>>,
    /// The user retried these, so their next attempt ignores the quiet period.
    waived: Mutex<HashSet<JobId>>,
    /// Bumped as a reply quiets a host, so a request waiting there looks again.
    changes: Version,
}

impl QuietHosts {
    pub fn waive(&self, job: JobId) {
        self.waived.lock().expect("quiet waivers lock").insert(job);
    }

    pub fn take_waiver(&self, job: JobId) -> bool {
        self.waived.lock().expect("quiet waivers lock").remove(&job)
    }

    fn hold(&self, host: &str, now: Instant, after: Duration) {
        let end = now + after;
        let mut ends = self.ends.lock().expect("quiet hosts lock");
        ends.retain(|_, until| now < *until);
        let until = ends.entry(host.to_owned()).or_insert(end);
        *until = (*until).max(end);
        drop(ends);
        self.changes.bump();
    }

    fn until(&self, host: &str, now: Instant) -> Option<Instant> {
        let mut ends = self.ends.lock().expect("quiet hosts lock");
        ends.retain(|_, until| now < *until);
        ends.get(host).copied()
    }
}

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

    pub fn hold_back(&self, failure: &AdapterFailure, now: Instant, backoff: &Backoff) {
        if let Retry::TransientAfter(after) = failure.retry {
            self.hosts.hold(&self.host, now, backoff.limit_after(after));
        }
    }

    pub fn until(&self, now: Instant) -> Option<Instant> {
        self.hosts.until(&self.host, now)
    }

    pub async fn quieted(&self, clock: &dyn ClockPort) -> Instant {
        let mut changes = self.hosts.changes.subscribe();
        loop {
            if let Some(until) = self.until(clock.now()) {
                return until;
            }
            changes.changed().await;
        }
    }
}
