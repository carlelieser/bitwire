//! Lateness once a wrong wall clock is right again: from the reading of a run
//! after which every reading reads the true time, a job starts to age within
//! `HELD` awake after the later of its completion and that reading plus the
//! largest error ahead of a window that kept step for an hour, and goes by the
//! first pass after its days from then, while the run lasts.

use super::bar::{Reading, SLACK};
use crate::support::history::DAY;

/// Three hours awake for the holds that start a job ageing (a watch, then
/// a hold in step that owes the jobs placed before it, then the next for
/// those placed meanwhile), and a pass to reach the last.
pub const HELD: i64 = 3 * 3_600 + EVERY;

/// The pass after its days from that start, and the slack a hold may gain
/// the trusted time.
const EVERY: i64 = 900;

#[derive(Clone, Debug, Default)]
pub struct Settled {
    from: Option<i64>,
    sleeps: Vec<(i64, i64)>,
}

impl Settled {
    pub fn take(&mut self, reading: Reading, is_excluded: bool) {
        if reading.error().abs() > SLACK || is_excluded {
            self.from = None;
        } else {
            self.from.get_or_insert(reading.truth);
        }
    }

    pub fn slept(&mut self, at: i64, length: i64) {
        self.sleeps.push((at, length));
    }

    pub fn restarted(&mut self) {
        *self = Self::default();
    }

    pub fn is_settled(&self) -> bool {
        self.from.is_some()
    }

    pub fn deadline(&self, origin: i64, days: u32, ahead: i64) -> Option<i64> {
        let from = self.from?;
        let ageing = self.awake_after(origin.max(from + ahead), HELD);
        Some(self.awake_after(ageing + i64::from(days) * DAY + SLACK, EVERY))
    }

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
