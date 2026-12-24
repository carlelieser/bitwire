//! Lateness once a wrong wall clock is right again (FEATURES F-3.4): from
//! the reading of a run after which every reading reads the true time, the
//! run's first if that start is not behind the last, or the one that sets
//! it right, a job starts to age within `HELD` awake after the later of
//! its completion and that reading plus the largest error ahead of a
//! window that kept step for an hour, and goes by the first pass after its
//! days from then, while the run lasts. The engine holds a reading only at
//! a pass, and the time between passes does not count while the machine
//! sleeps.

use super::bar::{Reading, SLACK};
use crate::support::history::DAY;

/// Three hours awake for the holds that start a job ageing (a watch, then
/// a hold in step that owes the jobs placed before it, then the next for
/// those placed meanwhile), and a pass to reach the last.
pub const HELD: i64 = 3 * 3_600 + EVERY;

/// The pass after its days from that start, and the slack a hold may gain
/// the trusted time.
const EVERY: i64 = 900;

/// Where the clock was right from in this run, by the readings so far, and
/// when the machine slept in it: the true time each sleep began at, and
/// its length.
#[derive(Clone, Debug, Default)]
pub struct Settled {
    from: Option<i64>,
    sleeps: Vec<(i64, i64)>,
}

impl Settled {
    /// Takes in a reading of this run, `is_excluded` when the bar
    /// excludes it: a wrong one, or one whose error began at a start
    /// behind the last, ends the span.
    pub fn take(&mut self, reading: Reading, is_excluded: bool) {
        if reading.error().abs() > SLACK || is_excluded {
            self.from = None;
        } else {
            self.from.get_or_insert(reading.truth);
        }
    }

    /// The machine sleeps from the true time `at` for `length` seconds.
    pub fn slept(&mut self, at: i64, length: i64) {
        self.sleeps.push((at, length));
    }

    /// The engine stops, or crashes: what follows is another run.
    pub fn restarted(&mut self) {
        *self = Self::default();
    }

    pub fn is_settled(&self) -> bool {
        self.from.is_some()
    }

    /// The true time a job listed from `origin` must be gone by under
    /// `days`, with `ahead` the largest error ahead that kept step for an
    /// hour so far; `None` while the clock is not right in this run.
    pub fn deadline(&self, origin: i64, days: u32, ahead: i64) -> Option<i64> {
        let from = self.from?;
        let ageing = self.awake_after(origin.max(from + ahead), HELD);
        Some(self.awake_after(ageing + i64::from(days) * DAY + SLACK, EVERY))
    }

    /// The true time the machine has been awake for `length` seconds
    /// after the true time `start`.
    fn awake_after(&self, start: i64, length: i64) -> i64 {
        let mut at = start;
        let mut left = length;
        for &(asleep, slept) in self
            .sleeps
            .iter()
            .filter(|(asleep, slept)| asleep + slept > start)
        {
            let awake = (asleep - at).max(0);
            if awake >= left {
                break;
            }
            left -= awake;
            at = at.max(asleep + slept);
        }
        at + left
    }
}
