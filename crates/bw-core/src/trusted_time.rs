//! The time the history ages by (FEATURES F-3.4): the wall clock, believed
//! while it keeps pace with the time that passed on a clock that counts
//! through sleep. A wall clock that falls behind is followed down at once,
//! and believed in place of the trusted time once it has kept pace for an
//! hour; one that runs ahead is believed only after it has kept pace with
//! its new reading for an hour.

use std::time::Duration;

use crate::time::Timestamp;

/// How far the wall clock may stray from the time that passed and still
/// keep pace: clock corrections and the seconds a pass takes stay within it.
pub const SLACK: Duration = Duration::from_secs(120);

/// How long a wall clock that ran ahead is watched before it is believed.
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
    /// The time to age by.
    Trusted(Timestamp),
    /// Nothing ages: the wall clock ran ahead, or nothing is known yet. It
    /// is believed at `until`, time since boot, if it keeps pace till then.
    Held { until: Duration },
}

/// The engine's belief about the wall clock.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TrustedTime {
    /// The newest reading believed; the time it expects is the trusted one.
    trusted: Option<Reading>,
    /// A reading ahead of `trusted`, watched until it has kept pace for [`HOLD`].
    held: Option<Reading>,
    /// A reading behind `trusted`, followed at once, and believed in its
    /// place once it has kept pace for [`HOLD`].
    lower: Option<Reading>,
}

impl TrustedTime {
    /// Belief at start: `seen`, the time last trusted, as of `at`; none
    /// when it is not known, so the first reading is held.
    pub fn starting_from(seen: Option<Timestamp>, at: Duration) -> Self {
        Self {
            trusted: seen.map(|wall| Reading { wall, at }),
            held: None,
            lower: None,
        }
    }

    /// Takes in a reading of the wall clock and says what to age by.
    pub fn observe(&mut self, now: Reading) -> Verdict {
        let Some(trusted) = self.trusted else {
            return self.hold(now);
        };
        if trusted.keeps_pace(now) {
            self.believe(now);
            return Verdict::Trusted(now.wall);
        }
        if trusted.drift(now) < 0 {
            // Behind: aging by the earlier time removes less. The belief
            // stays, so a clock that comes back to it is believed at once.
            self.held = None;
            self.follow_down(now);
            return Verdict::Trusted(now.wall);
        }
        self.hold(now)
    }

    /// The trusted time at `at`, as `history.seen` keeps it; `None` before
    /// any is.
    pub fn seen(&self, at: Duration) -> Option<Timestamp> {
        self.trusted.map(|trusted| trusted.expected(at))
    }

    /// When a job that completes at `now` starts to age: the wall clock,
    /// never later than the trusted time, and the trusted time when the
    /// wall clock is behind it beyond the slack. `None` while no time is
    /// trusted or the wall clock is ahead of it, so the pass sets it once
    /// one is.
    pub fn ageing_start(&self, now: Reading) -> Option<Timestamp> {
        let trusted = self.trusted?;
        if self.held.is_some() {
            return None;
        }
        let expected = trusted.expected(now.at);
        if trusted.keeps_pace(now) {
            return Some(Timestamp(now.wall.0.min(expected.0)));
        }
        (trusted.drift(now) < 0).then_some(expected)
    }

    fn believe(&mut self, now: Reading) {
        self.trusted = Some(now);
        self.held = None;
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

    fn hold(&mut self, now: Reading) -> Verdict {
        match self.held {
            Some(held) if held.keeps_pace(now) => {
                let until = held.at + HOLD;
                if now.at < until {
                    return Verdict::Held { until };
                }
                self.believe(now);
                Verdict::Trusted(now.wall)
            }
            _ => {
                self.held = Some(now);
                Verdict::Held { until: now.at + HOLD }
            }
        }
    }
}
