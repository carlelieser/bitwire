//! A connection that fails while others still run: its range waits out a
//! backoff without a permit, then opens again in line. Per-connection
//! retries stay inside `Active`; the attempt fails only when no connection
//! is left running and no range waits out a quiet period (ARCHITECTURE
//! §5.1).

use std::ops::Range;
use std::sync::Arc;
use std::time::Instant;

use bw_core::job::JobErrorKind;
use bw_core::log::LogEntry;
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
    /// connection still runs, with the claims of the response it did not
    /// finish checking. Otherwise, or once the range has used up its
    /// attempts, the failure ends the attempt.
    pub(super) fn on_failed(&mut self, link: &Link, halt: Halt, now: Instant) -> Result<(), Halt> {
        let unchecked = link.read.take_unchecked();
        let is_held = self.is_held(&link.segment);
        if is_held && unchecked.is_empty() {
            return Ok(());
        }
        let Halt::Failure { failure, .. } = &halt else {
            return Err(halt);
        };
        if self.running() == 0 && !self.has_given_back() {
            return Err(halt);
        }
        let retries = self.retries_after(link, failure);
        let Some(delay) = self.backoff.delay(failure, retries, &*self.random) else {
            return Err(standing(halt));
        };
        let due = now + delay;
        // A `Retry-After` holds back the job's other requests until `due`.
        self.fetch.quiet.hold_back(failure, now);
        self.note_failure(failure);
        if is_push_back(failure) {
            self.adapt.push_back(self.running());
        }
        // A racer still fetching the segment keeps its rest.
        let rest = (!is_held).then(|| link.segment.take_rest());
        for range in joined(unchecked, rest) {
            let pending = Pending {
                retries,
                ..Pending::of(link, range)
            };
            self.retrying.push(Retrying { pending, due });
        }
        Ok(())
    }

    /// Fetches again at once the bytes of a response that failed its
    /// content digest, even when another connection still holds the
    /// segment, unless the failure ends the job. The range checks keep
    /// their own count, so this uses none of the retry policy's tries; the
    /// bytes are asked for as they were, so the count knows them.
    pub(super) fn on_rejected(&mut self, link: &Link, halt: Halt) -> Result<(), Halt> {
        let (Some(claims), Halt::Failure { failure, .. }) = (link.read.rejected(), &halt) else {
            return Err(halt);
        };
        if failure.retry == Retry::Fatal {
            return Err(halt);
        }
        // A response shorter than its request leaves the segment's rest.
        let rest = Some(link.segment.take_rest()).filter(|rest| !rest.is_empty());
        let rest = rest.map(|range| Pending::of(link, range));
        let rechecks = joined(claims, None).into_iter().map(|range| Pending {
            is_recheck: true,
            ..Pending::of(link, range)
        });
        // The last in line opens first.
        self.unassigned.extend(rest.into_iter().chain(rechecks));
        Ok(())
    }

    /// Queues again, for the next connection, claims of a response the
    /// ended connection did not finish checking, and what it gave back.
    pub(super) fn requeue(&mut self, link: &Link) {
        let unchecked = link.read.take_unchecked().into_iter();
        self.unassigned
            .extend(unchecked.map(|range| Pending::of(link, range)));
        let given_back = link.read.take_given_back().map(|range| Pending {
            is_given_back: true,
            ..Pending::of(link, range)
        });
        self.unassigned.extend(given_back);
    }

    /// Logs the failure with the job's next checkpoint.
    fn note_failure(&self, failure: &AdapterFailure) {
        let at = self.fetch.clock.wall();
        let entry = LogEntry::connection_failed(at, failure.kind, failure.message.clone());
        self.fetch.progress.note(entry);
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

    /// When the next backoff, or the job's or host's quiet period, is over.
    pub(super) fn next_due(&self, now: Instant) -> Option<Instant> {
        let backoffs = self.retrying.iter().map(|retrying| retrying.due);
        backoffs.chain(self.fetch.quiet.until(now)).min()
    }

    pub(super) fn is_quiet(&self, now: Instant) -> bool {
        self.fetch.quiet.until(now).is_some()
    }

    /// A range given back to wait out a quiet period is still in line: it
    /// is work of this attempt, as a running connection's range is.
    fn has_given_back(&self) -> bool {
        self.unassigned.iter().any(|pending| pending.is_given_back)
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
