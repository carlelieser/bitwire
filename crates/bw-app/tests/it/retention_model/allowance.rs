//! Read from the bar's windows and readings alone, never from what the engine
//! wrote.

use super::bar::{Bar, Held, Reading, SLACK};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp {
    pub seen_at: i64,
    pub ages_from: i64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Allowance {
    pub ahead: i64,
    pub behind: i64,
}

impl Allowance {
    pub fn total(self) -> i64 {
        SLACK + self.ahead + self.behind
    }
}

impl Held {
    fn is_superseded(self, held: &[Self], now: i64) -> bool {
        held.iter()
            .any(|later| later.from > self.from && later.qualified <= now)
    }

    fn excuses(self, origin: i64, stamp: Stamp) -> Option<i64> {
        let first = self.from.max(origin);
        let last = self.through.min(stamp.seen_at);
        let is_read = (first + self.error - SLACK..=last + self.error + SLACK).contains(&stamp.ages_from);
        let is_held = self.qualified <= stamp.seen_at;
        (is_held && first <= last && is_read).then(|| (origin - first - self.error).max(0))
    }
}

impl Bar {
    pub fn allowance(&self, origin: i64, stamp: Option<Stamp>, now: i64) -> Allowance {
        let held = self.held();
        Allowance {
            ahead: ahead(&held, now, self.last()),
            behind: stamp.map_or(0, |stamp| behind(&held, origin, stamp)),
        }
    }
}

/// No more than the reading `now` is ahead: a reading that corrects the clock
/// ends what a window ahead allows.
fn ahead(held: &[Held], now: i64, last: Option<Reading>) -> i64 {
    let largest = held
        .iter()
        .filter(|window| window.error > 0 && window.from <= now && !window.is_superseded(held, now))
        .map(|window| window.error)
        .max()
        .unwrap_or(0);
    let reads = last.map_or(0, |reading| reading.error().max(0));
    largest.min(reads)
}

fn behind(held: &[Held], origin: i64, stamp: Stamp) -> i64 {
    held.iter()
        .filter(|window| window.error < 0)
        .filter_map(|window| window.excuses(origin, stamp))
        .max()
        .unwrap_or(0)
}
