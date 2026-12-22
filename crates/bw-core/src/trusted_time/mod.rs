//! The time the history ages by (FEATURES F-3.4): the wall clock, believed
//! while it keeps pace with the time that passed on a clock that counts
//! through sleep. A wall clock that falls behind is followed down at once,
//! and believed in place of the trusted time once it has kept pace for an
//! hour. One that reads ahead, as every start after a shutdown does, is
//! watched across restarts until it has kept pace for an hour of running
//! time in all; meanwhile the history ages by the time last believed and
//! the running time since, which is never later than the real time.

use std::time::Duration;

use crate::time::Timestamp;

mod pending;
mod stored;

use pending::Pending;
pub use stored::{NotAPending, Stored, StoredPending};

/// How far the wall clock may stray from the time that passed and still
/// keep pace: clock corrections and the seconds a pass takes stay within it.
pub const SLACK: Duration = Duration::from_secs(120);

/// How much running time a wall clock that reads ahead is watched for
/// before it is believed.
pub const HOLD: Duration = Duration::from_secs(3_600);

/// A wall time, and the time since boot it was read at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reading {
    pub wall: Timestamp,
    pub at: Duration,
}

impl Reading {
    /// The wall time `later` should read, had the wall clock kept pace
    /// since this reading.
    fn expected(self, later: Duration) -> Timestamp {
        let passed = later.saturating_sub(self.at).as_secs();
        Timestamp(
            self.wall
                .0
                .saturating_add(i64::try_from(passed).unwrap_or(i64::MAX)),
        )
    }

    /// How many seconds `later` reads ahead of what this reading expects;
    /// negative is behind.
    fn drift(self, later: Self) -> i64 {
        later.wall.0.saturating_sub(self.expected(later.at).0)
    }

    fn keeps_pace(self, later: Self) -> bool {
        self.drift(later).unsigned_abs() <= SLACK.as_secs()
    }
}

/// What a pass may age the history by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// The time to age by: the trusted time, or a wall clock behind it.
    Trusted(Timestamp),
    /// A wall clock reading ahead of the trusted time, watched before it
    /// is believed.
    Pending(Watch),
}

/// A wall clock reading being watched.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Watch {
    /// The time last believed and the running time since; `None` before
    /// any time was believed.
    pub lower: Option<Timestamp>,
    /// What the watched wall clock reads now.
    pub reading: Timestamp,
    /// The running time still to watch it for before it is believed.
    pub remaining: Duration,
}

impl Verdict {
    /// The time the history may age by now: never later than the real
    /// time, while a reading ahead is watched.
    pub fn age_by(self) -> Option<Timestamp> {
        match self {
            Self::Trusted(at) => Some(at),
            Self::Pending(watch) => watch.lower,
        }
    }
}

/// The engine's belief about the wall clock.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TrustedTime {
    /// The newest reading believed; the time it expects is the trusted one.
    trusted: Option<Reading>,
    /// A reading ahead of `trusted`, watched until it has kept pace for [`HOLD`].
    pending: Option<Pending>,
    /// A reading behind `trusted`, followed at once, and believed in its
    /// place once it has kept pace for [`HOLD`].
    lower: Option<Reading>,
    /// The highest trusted time ever believed: no job starts to age before
    /// it, so a wall clock behind it, believed for a while and then set
    /// right, never makes the jobs that completed meanwhile look old.
    highest: Option<Timestamp>,
}

impl TrustedTime {
    /// Belief at start, from what the last run stored, as of `at`.
    pub fn starting_from(stored: Stored, at: Duration) -> Self {
        Self {
            trusted: stored.seen.map(|wall| Reading { wall, at }),
            pending: stored.pending.map(Pending::stored),
            lower: None,
            highest: stored.highest.max(stored.seen),
        }
    }

    /// What to store at `at`, so the next start goes on from here.
    pub fn stored(&self, at: Duration) -> Stored {
        Stored {
            seen: self.lower_bound(at),
            highest: self.highest.max(self.lower_bound(at)),
            pending: self.pending.map(|pending| pending.to_store(at)),
        }
    }

    /// Takes in a reading of the wall clock and says what to age by.
    pub fn observe(&mut self, now: Reading) -> Verdict {
        self.pending = self.pending.and_then(|pending| pending.follow(now));
        let verdict = match self.pending {
            Some(pending) => self.watch(pending, now),
            None => self.judge(now),
        };
        self.highest = self.highest.max(self.lower_bound(now.at));
        verdict
    }

    /// When a job that completes at `now` starts to age: the wall clock in
    /// step with the trusted time, never later than it, and never before
    /// the highest time ever believed. `None` when no such time is known
    /// now: no time is trusted, a reading ahead is watched, the wall clock
    /// is behind the trusted time, or the trusted time is behind the
    /// highest beyond the slack; the first pass that knows one sets it.
    pub fn ageing_start(&self, now: Reading) -> Option<Timestamp> {
        let trusted = self.trusted?;
        let is_known = self.pending.is_none() && trusted.keeps_pace(now);
        if !is_known {
            return None;
        }
        let at = now.wall.min(trusted.expected(now.at));
        let Some(highest) = self.highest else {
            return Some(at);
        };
        let slack = i64::try_from(SLACK.as_secs()).unwrap_or(i64::MAX);
        let is_below = at.0 < highest.0.saturating_sub(slack);
        (!is_below).then_some(at.max(highest))
    }

    fn lower_bound(&self, at: Duration) -> Option<Timestamp> {
        self.trusted.map(|trusted| trusted.expected(at))
    }

    /// A reading with no watch under way: believed in step, followed down
    /// behind, and watched ahead or when nothing is known.
    fn judge(&mut self, now: Reading) -> Verdict {
        let Some(trusted) = self.trusted else {
            return self.begin_watch(now);
        };
        if trusted.keeps_pace(now) {
            self.believe(now);
            return Verdict::Trusted(now.wall);
        }
        if trusted.drift(now) < 0 {
            // Behind: aging by the earlier time removes less. The belief
            // stays, so a clock that comes back to it is believed at once.
            self.follow_down(now);
            return Verdict::Trusted(now.wall);
        }
        self.begin_watch(now)
    }

    fn begin_watch(&mut self, now: Reading) -> Verdict {
        let pending = Pending::begin(now);
        self.pending = Some(pending);
        self.watch(pending, now)
    }

    /// Believes the watched reading once it has kept pace for [`HOLD`].
    fn watch(&mut self, pending: Pending, now: Reading) -> Verdict {
        let watched = pending.watched(now.at);
        if watched >= HOLD {
            self.believe(now);
            return Verdict::Trusted(now.wall);
        }
        Verdict::Pending(Watch {
            lower: self.lower_bound(now.at),
            reading: now.wall,
            remaining: HOLD - watched,
        })
    }

    fn believe(&mut self, now: Reading) {
        self.trusted = Some(now);
        self.pending = None;
        self.lower = None;
    }

    /// Watches a wall clock behind the trusted time, and believes it once
    /// it has kept pace for [`HOLD`]: it was put right, not glitched.
    fn follow_down(&mut self, now: Reading) {
        match self.lower {
            Some(lower) if lower.keeps_pace(now) => {
                if now.at >= lower.at + HOLD {
                    self.believe(now);
                }
            }
            _ => self.lower = Some(now),
        }
    }
}
