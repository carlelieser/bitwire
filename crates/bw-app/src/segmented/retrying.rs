//! A connection that fails while others still run: its range waits out a
//! backoff without a permit, then opens again in line. Per-connection
//! retries stay inside `Active`; the attempt fails only when no connection
//! is left running (ARCHITECTURE §5.1).

use std::ops::Range;
use std::sync::Arc;
use std::time::Instant;

use bw_core::job::JobErrorKind;
use bw_core::ports::{AdapterFailure, Retry};

use super::link::Link;
use super::segment::Segment;
use super::{Connections, Pending};
use crate::actor::Halt;
use crate::retry::is_offline;

/// A failed connection's range, waiting out its backoff.
#[derive(Debug)]
pub(super) struct Retrying {
    pub pending: Pending,
    pub due: Instant,
}

impl Connections {
    /// Retries the failed connection's range on its own while another
    /// connection still runs, with the `unchecked` claims of the response
    /// it did not finish checking. Otherwise, or once the range has used up
    /// its attempts, the failure ends the attempt.
    pub(super) fn on_failed(
        &mut self,
        link: &Link,
        unchecked: Vec<Range<u64>>,
        halt: Halt,
        now: Instant,
    ) -> Result<(), Halt> {
        let is_held = self.is_held(&link.segment);
        if is_held && unchecked.is_empty() {
            return Ok(());
        }
        let Halt::Failure { failure, .. } = &halt else {
            return Err(halt);
        };
        if self.running() == 0 {
            return Err(halt);
        }
        let retries = self.retries_after(link, failure);
        let Some(delay) = self.backoff.delay(failure, retries) else {
            return Err(standing(halt));
        };
        let due = now + delay;
        self.hold_back(failure, due);
        // A racer still fetching the segment keeps its rest.
        let rest = (!is_held).then(|| link.segment.take_rest());
        for range in joined(unchecked, rest) {
            let pending = Pending { range, retries };
            self.retrying.push(Retrying { pending, due });
        }
        Ok(())
    }

    /// Fetches again, after a backoff, the bytes of a response that failed
    /// its content digest, even when another connection still holds the
    /// segment. Each failure uses a try; the last fails the attempt, and
    /// with no other connection running the attempt retries them itself.
    pub(super) fn on_rejected(&mut self, link: &Link, halt: Halt, now: Instant) -> Result<(), Halt> {
        let (Some(range), Halt::Failure { failure, .. }) = (link.read.rejected(), &halt) else {
            return Err(halt);
        };
        if self.running() == 0 {
            return Err(halt);
        }
        let retries = link.retries + 1;
        let Some(delay) = self.backoff.delay(failure, retries) else {
            return Err(standing(halt));
        };
        // A response shorter than its request leaves the segment's rest.
        let rest = Some(link.segment.take_rest()).filter(|rest| !rest.is_empty());
        for range in std::iter::once(range).chain(rest) {
            let pending = Pending { range, retries };
            self.retrying.push(Retrying {
                pending,
                due: now + delay,
            });
        }
        Ok(())
    }

    /// How many tries the range has used once `failure` ends one. A network
    /// failure while the machine is offline uses none (FEATURES F-2.3).
    fn retries_after(&self, link: &Link, failure: &AdapterFailure) -> u32 {
        if is_offline(&*self.net_env, failure) {
            link.retries
        } else if link.has_progressed() {
            1
        } else {
            link.retries + 1
        }
    }

    /// A server that pushed back gets fewer connections, and no new request
    /// before its `Retry-After` is over.
    fn hold_back(&mut self, failure: &AdapterFailure, due: Instant) {
        if is_push_back(failure) {
            self.adapt.push_back(self.running());
        }
        if matches!(failure.retry, Retry::TransientAfter(_)) {
            self.quiet_until = self.quiet_until.max(Some(due));
        }
    }

    /// Puts every range whose backoff is over back in line for a connection.
    pub(super) fn on_due(&mut self, now: Instant) {
        let (due, waiting) = std::mem::take(&mut self.retrying)
            .into_iter()
            .partition::<Vec<_>, _>(|retrying| retrying.due <= now);
        self.retrying = waiting;
        self.unassigned
            .extend(due.into_iter().map(|retrying| retrying.pending));
        self.fill(now);
        self.publish();
    }

    /// When the next backoff, or the host's quiet period, is over.
    pub(super) fn next_due(&self, now: Instant) -> Option<Instant> {
        let backoffs = self.retrying.iter().map(|retrying| retrying.due);
        backoffs.chain(self.host_quiet_until(now)).min()
    }

    pub(super) fn is_quiet(&self, now: Instant) -> bool {
        let is_job_quiet = self.quiet_until.is_some_and(|until| now < until);
        is_job_quiet || self.host_quiet_until(now).is_some()
    }

    fn host_quiet_until(&self, now: Instant) -> Option<Instant> {
        self.caps.quiet_until(now)
    }

    /// Another connection, such as a racer, still fetches the segment.
    fn is_held(&self, segment: &Arc<Segment>) -> bool {
        self.active()
            .any(|(_, other)| Arc::ptr_eq(&other.segment, segment))
    }
}

/// `ranges` and then `rest`, without empty ones, each joined to the one
/// before when they touch.
fn joined(ranges: Vec<Range<u64>>, rest: Option<Range<u64>>) -> Vec<Range<u64>> {
    let mut joined: Vec<Range<u64>> = Vec::new();
    for range in ranges.into_iter().chain(rest).filter(|range| !range.is_empty()) {
        match joined.last_mut() {
            Some(last) if last.end == range.start => last.end = range.end,
            _ => joined.push(range),
        }
    }
    joined
}

/// The failure stands for the whole job: its range used up its attempts, or
/// it cannot be retried at all.
fn standing(halt: Halt) -> Halt {
    match halt {
        Halt::Failure {
            mut failure,
            has_progressed,
        } => {
            failure.retry = Retry::Fatal;
            Halt::Failure {
                failure,
                has_progressed,
            }
        }
        other => other,
    }
}

/// The server asked for fewer requests (429, 503, other 5xx).
fn is_push_back(failure: &AdapterFailure) -> bool {
    failure.kind == JobErrorKind::HttpStatus && failure.retry != Retry::Fatal
}
