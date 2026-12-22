//! A wall clock reading ahead of the trusted time, watched across restarts
//! until it has kept pace for an hour of running time in all.

use std::time::Duration;

use super::{Reading, SLACK, StoredPending};
use crate::time::Timestamp;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Pending {
    /// The wall clock reading first watched.
    first: Timestamp,
    anchor: Anchor,
    /// The running time watched up to the anchor.
    watched: Duration,
}

/// Where the watched reading is followed from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Anchor {
    /// As a start finds it stored: the wall time it was last expected at.
    /// The time the engine was off is not known, so a reading after a
    /// start can be checked only for not being behind it.
    Stored(Timestamp),
    /// A reading of this run, which the wall clock must keep pace with.
    Read(Reading),
}

impl Pending {
    pub(super) fn begin(now: Reading) -> Self {
        Self {
            first: now.wall,
            anchor: Anchor::Read(now),
            watched: Duration::ZERO,
        }
    }

    pub(super) fn stored(stored: StoredPending) -> Self {
        Self {
            first: stored.first,
            anchor: Anchor::Stored(stored.expected),
            watched: stored.watched,
        }
    }

    pub(super) fn to_store(self, at: Duration) -> StoredPending {
        StoredPending {
            first: self.first,
            expected: self.expected(at),
            watched: self.watched(at),
        }
    }

    /// This watch followed to `now`, or `None` when `now` is not in step
    /// with it: behind it beyond the slack after a start, or off it either
    /// way while running.
    pub(super) fn follow(self, now: Reading) -> Option<Self> {
        match self.anchor {
            Anchor::Stored(expected) => {
                let is_behind = now.wall.0 < expected.0.saturating_sub(slack_seconds());
                let resumed = Self {
                    anchor: Anchor::Read(now),
                    ..self
                };
                (!is_behind).then_some(resumed)
            }
            Anchor::Read(anchor) => anchor.keeps_pace(now).then_some(self),
        }
    }

    /// What this watch has confirmed by `at`: the reading first watched
    /// plus the running time watched since.
    pub(super) fn believed(self, at: Duration) -> Reading {
        let watched = i64::try_from(self.watched(at).as_secs()).unwrap_or(i64::MAX);
        Reading {
            wall: Timestamp(self.first.0.saturating_add(watched)),
            at,
        }
    }

    /// Whether `now` keeps pace with the reading this run watches.
    pub(super) fn is_in_step(self, now: Reading) -> bool {
        match self.anchor {
            Anchor::Stored(_) => false,
            Anchor::Read(anchor) => anchor.keeps_pace(now),
        }
    }

    /// The running time this reading has been watched for, by `at`.
    pub(super) fn watched(self, at: Duration) -> Duration {
        match self.anchor {
            Anchor::Stored(_) => self.watched,
            Anchor::Read(anchor) => self.watched + at.saturating_sub(anchor.at),
        }
    }

    fn expected(self, at: Duration) -> Timestamp {
        match self.anchor {
            Anchor::Stored(expected) => expected,
            Anchor::Read(anchor) => anchor.expected(at),
        }
    }
}

fn slack_seconds() -> i64 {
    i64::try_from(SLACK.as_secs()).unwrap_or(i64::MAX)
}
