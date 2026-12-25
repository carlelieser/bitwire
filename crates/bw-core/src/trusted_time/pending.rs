use std::time::Duration;

use super::reading::slack_seconds;
use super::{Reading, StoredPending};
use crate::time::Timestamp;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Pending {
    first: Timestamp,
    anchor: Anchor,
    watched: Duration,
    completions: u64,
    /// A resumed watch believes a time behind the real one by the time the engine was off.
    is_resumed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Anchor {
    /// How long the engine was off is not known, so a later reading can be checked only for not
    /// being behind this.
    Stored(Timestamp),
    /// No reading of this run that keeps pace with it earns the watch running time.
    Start(Reading),
    Read {
        reading: Reading,
        /// Until this run adds running time, a reading off it, such as a clock the network stepped
        /// just after the start, is checked as a start is.
        resumed_from: Option<Timestamp>,
    },
}

impl Pending {
    pub(super) fn begin(now: Reading, completions: u64) -> Self {
        Self {
            first: now.wall,
            anchor: Anchor::Read {
                reading: now,
                resumed_from: None,
            },
            watched: Duration::ZERO,
            completions,
            is_resumed: false,
        }
    }

    pub(super) fn begin_behind(now: Reading, completions: u64) -> Self {
        Self {
            anchor: Anchor::Start(now),
            ..Self::begin(now, completions)
        }
    }

    pub(super) fn stored(stored: StoredPending) -> Self {
        Self {
            first: stored.first,
            anchor: Anchor::Stored(stored.expected),
            watched: stored.watched,
            completions: stored.completions,
            is_resumed: true,
        }
    }

    pub(super) fn to_store(self, at: Duration) -> Option<StoredPending> {
        let is_behind = matches!(self.anchor, Anchor::Start(_));
        (!is_behind).then(|| StoredPending {
            first: self.first,
            expected: self.expected(at),
            watched: self.watched(at),
            completions: self.completions,
        })
    }

    /// A belief it leads to starts only the jobs placed up to this ageing.
    pub(super) fn completions(self) -> u64 {
        self.completions
    }

    pub(super) fn is_resumed(self) -> bool {
        self.is_resumed
    }

    pub(super) fn follow(self, now: Reading, floor: Option<Timestamp>) -> Option<Self> {
        match self.anchor {
            Anchor::Stored(expected) => self.resume(expected, now),
            Anchor::Start(reading) if reading.keeps_pace(now) => Some(self),
            Anchor::Start(reading) => self.step_back(reading, now, floor),
            Anchor::Read {
                reading,
                resumed_from,
            } if reading.keeps_pace(now) => {
                let has_added = now.at > reading.at;
                let anchor = Anchor::Read {
                    reading,
                    resumed_from: resumed_from.filter(|_| !has_added),
                };
                Some(Self { anchor, ..self })
            }
            Anchor::Read {
                resumed_from: Some(expected),
                ..
            } => self.resume(expected, now),
            Anchor::Read { reading, .. } => self.step_back(reading, now, floor),
        }
    }

    /// A clock the network steps back after a start that read ahead keeps its watch, but no running
    /// time from before the step counts for the reading stepped to.
    fn step_back(self, anchor: Reading, now: Reading, floor: Option<Timestamp>) -> Option<Self> {
        let step = anchor.drift(now).saturating_neg();
        let is_above_floor = floor.is_none_or(|floor| now.wall.0 > floor.0.saturating_add(slack_seconds()));
        (step > 0 && is_above_floor).then(|| Self::begin(now, self.completions))
    }

    fn resume(self, expected: Timestamp, now: Reading) -> Option<Self> {
        let is_behind = now.wall.0 < expected.0.saturating_sub(slack_seconds());
        let anchor = Anchor::Read {
            reading: now,
            resumed_from: Some(expected),
        };
        (!is_behind).then_some(Self { anchor, ..self })
    }

    pub(super) fn believed(self, at: Duration) -> Reading {
        let watched = i64::try_from(self.watched(at).as_secs()).unwrap_or(i64::MAX);
        let confirmed = Timestamp(self.first.0.saturating_add(watched));
        Reading {
            wall: confirmed.min(self.expected(at)),
            at,
        }
    }

    pub(super) fn watched(self, at: Duration) -> Duration {
        match self.anchor {
            Anchor::Stored(_) | Anchor::Start(_) => self.watched,
            Anchor::Read { reading, .. } => self.watched + at.saturating_sub(reading.at),
        }
    }

    fn expected(self, at: Duration) -> Timestamp {
        match self.anchor {
            Anchor::Stored(expected) => expected,
            Anchor::Start(reading) => reading.expected(at),
            Anchor::Read { reading, .. } => reading.expected(at),
        }
    }
}
