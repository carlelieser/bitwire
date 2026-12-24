//! A wall clock reading ahead of the trusted time, watched across restarts
//! until it has kept pace for an hour of running time in all.

use std::time::Duration;

use super::reading::slack_seconds;
use super::{Reading, StoredPending};
use crate::time::Timestamp;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Pending {
    /// The wall clock reading first watched.
    first: Timestamp,
    anchor: Anchor,
    /// The running time watched up to the anchor.
    watched: Duration,
    /// The last place in the completion order handed out as `first` was
    /// read.
    completions: u64,
    /// Whether a start found it stored: it then believes a time behind the
    /// real one by the time the engine was off.
    is_resumed: bool,
}

/// Where the watched reading is followed from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Anchor {
    /// As a start finds it stored: the wall time it was last expected at.
    /// The time the engine was off is not known, so a reading after a
    /// start can be checked only for not being behind it.
    Stored(Timestamp),
    /// A run's first reading behind the time the last run's last reading
    /// expected: no reading of this run that keeps pace with it earns the
    /// watch running time; one off it is taken as off a reading of this
    /// run, and a stop stores none of it.
    Start(Reading),
    /// A reading of this run, which the wall clock must keep pace with.
    Read {
        reading: Reading,
        /// The stored expected time it was resumed against, while this run
        /// has added no running time: a reading off it then, such as a
        /// clock stepped by the network just after the start, is checked
        /// again as a start is.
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

    /// As [`Self::begin`], for a run's first reading behind the last run's
    /// last: no running time is watched on it.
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

    /// What a stop stores of this watch; `None` for one begun at a start
    /// behind the last, which never watches any running time.
    pub(super) fn to_store(self, at: Duration) -> Option<StoredPending> {
        let is_behind = matches!(self.anchor, Anchor::Start(_));
        (!is_behind).then(|| StoredPending {
            first: self.first,
            expected: self.expected(at),
            watched: self.watched(at),
            completions: self.completions,
        })
    }

    /// The last place in the completion order handed out as the reading
    /// was first watched: a belief it leads to starts only the jobs placed
    /// up to it ageing.
    pub(super) fn completions(self) -> u64 {
        self.completions
    }

    /// Whether a start found this watch stored, rather than this run
    /// beginning it.
    pub(super) fn is_resumed(self) -> bool {
        self.is_resumed
    }

    /// This watch followed to `now`, or `None` when `now` is not in step
    /// with it: behind the stored expected time beyond the slack after a
    /// start or off the anchor before this run added running time, or,
    /// once it has, ahead of the anchor or not ahead of `floor`, the lower
    /// bound, beyond the slack.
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

    /// Watches `now`, behind `anchor` beyond the slack, afresh from no
    /// running time, keeping the place in the completion order the watch
    /// began at, unless `now` is not ahead of `floor` beyond the slack: a
    /// clock the network steps back after a start that read ahead keeps
    /// its watch, and an hour must pass on the reading stepped to, as no
    /// running time before the step was watched on it.
    fn step_back(self, anchor: Reading, now: Reading, floor: Option<Timestamp>) -> Option<Self> {
        let step = anchor.drift(now).saturating_neg();
        let is_above_floor = floor.is_none_or(|floor| now.wall.0 > floor.0.saturating_add(slack_seconds()));
        (step > 0 && is_above_floor).then(|| Self::begin(now, self.completions))
    }

    /// Goes on from `now` with the time watched before, unless `now` is
    /// behind `expected` beyond the slack.
    fn resume(self, expected: Timestamp, now: Reading) -> Option<Self> {
        let is_behind = now.wall.0 < expected.0.saturating_sub(slack_seconds());
        let anchor = Anchor::Read {
            reading: now,
            resumed_from: Some(expected),
        };
        (!is_behind).then_some(Self { anchor, ..self })
    }

    /// What this watch has confirmed by `at`: the reading first watched
    /// plus the running time watched since, never later than the anchor
    /// expects.
    pub(super) fn believed(self, at: Duration) -> Reading {
        let watched = i64::try_from(self.watched(at).as_secs()).unwrap_or(i64::MAX);
        let confirmed = Timestamp(self.first.0.saturating_add(watched));
        Reading {
            wall: confirmed.min(self.expected(at)),
            at,
        }
    }

    /// The running time this reading has been watched for, by `at`.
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
