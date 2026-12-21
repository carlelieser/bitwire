//! When a job's connections may send their next request: not while the job,
//! or its host for every job, is quiet after a `Retry-After` (FEATURES F-2.3).

use std::sync::Mutex;
use std::time::Instant;

use bw_core::ports::{AdapterFailure, Retry};

use crate::caps::HostCaps;
use crate::retry::Backoff;

pub(crate) struct Quiet {
    /// The server asked this job for no new request before this.
    until: Mutex<Option<Instant>>,
    caps: HostCaps,
    backoff: Backoff,
}

impl Quiet {
    /// The quiet periods of a job whose connections go under `caps`.
    pub fn new(caps: HostCaps, backoff: Backoff) -> Self {
        Self {
            until: Mutex::new(None),
            caps,
            backoff,
        }
    }

    /// Quiets the job, and its host for every job, when `failure` carries a
    /// `Retry-After`, for as long as the backoff honors one; the job for at
    /// least the retry gap, as its retry waits that long.
    pub fn hold_back(&self, failure: &AdapterFailure, now: Instant) {
        let Retry::TransientAfter(after) = failure.retry else {
            return;
        };
        let end = now + self.backoff.quiet_after(after);
        let mut until = self.until.lock().expect("quiet lock");
        *until = (*until).max(Some(end));
        drop(until);
        self.hold_back_host(failure, now);
    }

    /// Quiets the job's host for every job when `failure` carries a
    /// `Retry-After`, for as long as the backoff honors one.
    pub fn hold_back_host(&self, failure: &AdapterFailure, now: Instant) {
        if let Some(host) = self.caps.quiet() {
            host.hold_back(failure, now, &self.backoff);
        }
    }

    /// When the quiet period in force at `now` ends, if one is.
    pub fn until(&self, now: Instant) -> Option<Instant> {
        let job = self
            .until
            .lock()
            .expect("quiet lock")
            .filter(|until| now < *until);
        job.into_iter().chain(self.caps.quiet_until(now)).max()
    }
}
