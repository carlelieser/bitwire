//! The time the history ages by (FEATURES F-3.4): the wall clock, believed
//! while it keeps pace with the time that passed on a clock that counts
//! through sleep. In step means within [`SLACK`] of what a reading expects
//! after the time since it; the lower bound is the trusted time plus the
//! running time since it was believed. Each pass, each mark while a
//! reading is watched, and each stop takes in a reading, by these rules:
//!
//! | Belief before                   | The reading                         | Belief after; what the history ages by |
//! |---------------------------------|-------------------------------------|----------------------------------------|
//! | nothing trusted, no watch       | any                                 | watch it from nothing; nothing ages    |
//! | trusted, no watch               | in step                             | believe it; age by it                  |
//! | trusted, no watch               | behind beyond the slack             | follow it down: age by it; believe it once it kept step with itself for [`HOLD`] |
//! | trusted, no watch               | ahead beyond the slack              | watch it from nothing; age by the lower bound |
//! | watch the last run stored       | not behind its expected time beyond the slack | resume it from this reading with its watched time |
//! | watch the last run stored       | behind its expected time beyond the slack | drop it; take the reading as with no watch |
//! | watch read in this run          | in step with it                     | add the running time since; age by the lower bound |
//! | watch resumed, no running time added in this run | off it             | as a watch the last run stored: resume it from this reading with its watched time, or drop it |
//! | watch with running time added in this run | off it                    | drop it; take the reading as with no watch |
//! | watch whose time reaches [`HOLD`] | any                               | believe its first reading plus the running time watched, never the reading now; then take the reading as with no watch |
//!
//! A job that completes starts to age, never before the highest time ever
//! believed: at the wall clock in step with the trusted time, never later
//! than it; at the wall clock in step with a watched reading, while no
//! reading of this run was in step with the trusted time (as at every start
//! after a shutdown, unlike a jump while the engine ran); otherwise at the
//! first pass that knows such a time.

use std::time::Duration;

use crate::time::Timestamp;

mod pending;
mod reading;
mod stored;
mod verdict;

use pending::Pending;
pub use reading::Reading;
pub use stored::{NotAPending, Stored, StoredPending};
pub use verdict::{Verdict, Watch};

/// How far the wall clock may stray from the time that passed and still
/// keep pace: clock corrections and the seconds a pass takes stay within it.
pub const SLACK: Duration = Duration::from_secs(120);

/// How much running time a wall clock that reads ahead is watched for
/// before it is believed.
pub const HOLD: Duration = Duration::from_secs(3_600);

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
    /// A reading of this run was in step with the trusted time, so a
    /// reading ahead watched since jumped while the engine ran.
    has_been_in_step: bool,
}

impl TrustedTime {
    /// Belief at start, from what the last run stored, as of `at`.
    pub fn starting_from(stored: Stored, at: Duration) -> Self {
        Self {
            trusted: stored.seen.map(|wall| Reading { wall, at }),
            pending: stored.pending.map(Pending::stored),
            lower: None,
            highest: stored.highest.max(stored.seen),
            has_been_in_step: false,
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

    /// When a job that completes at `now` starts to age, never before the
    /// highest time ever believed: the wall clock in step with the trusted
    /// time, never later than it; or, while a reading ahead watched since
    /// this run began is in step with the wall clock, as every start after
    /// a shutdown finds it, that reading. `None` when no such time is known
    /// now: no time is trusted, a reading that jumped ahead while the
    /// engine ran is watched, the wall clock is behind the trusted time,
    /// or the time is behind the highest beyond the slack; the first pass
    /// that knows one sets it.
    pub fn ageing_start(&self, now: Reading) -> Option<Timestamp> {
        let at = self.known_start(now)?;
        let Some(highest) = self.highest else {
            return Some(at);
        };
        let slack = i64::try_from(SLACK.as_secs()).unwrap_or(i64::MAX);
        let is_below = at.0 < highest.0.saturating_sub(slack);
        (!is_below).then_some(at.max(highest))
    }

    fn known_start(&self, now: Reading) -> Option<Timestamp> {
        let trusted = self.trusted?;
        match self.pending {
            None => trusted
                .keeps_pace(now)
                .then(|| now.wall.min(trusted.expected(now.at))),
            Some(pending) => {
                let is_ahead_since_start = !self.has_been_in_step && pending.is_in_step(now);
                is_ahead_since_start.then_some(now.wall)
            }
        }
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
            self.has_been_in_step = true;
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

    /// Once the watched reading has kept pace for [`HOLD`], believes it
    /// plus the running time watched, never the wall clock now: a start
    /// can be checked only for not being behind the last run, so a later
    /// start that read ahead must not inherit the time watched before it.
    /// The reading now is then taken as against that belief.
    fn watch(&mut self, pending: Pending, now: Reading) -> Verdict {
        let watched = pending.watched(now.at);
        if watched >= HOLD {
            self.believe(pending.believed(now.at));
            return self.judge(now);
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
