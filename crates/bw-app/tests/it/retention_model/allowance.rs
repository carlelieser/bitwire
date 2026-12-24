//! How much earlier than due by the true time one job may go: from the
//! windows of the bar and the readings alone, never from what the engine
//! wrote. See the definitions at the top of `mod.rs`.

use super::bar::{Bar, Held, Reading, SLACK};

/// A job's ageing start as first seen written: the true time it was seen
/// at, and the time it ages from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp {
    pub seen_at: i64,
    pub ages_from: i64,
}

/// How much earlier than due by the true time one job may go.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Allowance {
    /// What a window ahead still in force at the removal allows.
    pub ahead: i64,
    /// What a window behind allows an ageing start that equals a time it
    /// read while the job was listed.
    pub behind: i64,
}

impl Allowance {
    pub fn total(self) -> i64 {
        SLACK + self.ahead + self.behind
    }
}

impl Held {
    /// Whether a later window superseded it by `now`: one that began after
    /// it and kept step for an hour by then.
    fn is_superseded(self, held: &[Self], now: i64) -> bool {
        held.iter()
            .any(|later| later.from > self.from && later.qualified <= now)
    }

    /// What it allows an ageing start at `ages_from`, seen written at
    /// `seen_at`, of a job listed from `origin`: when the start is within
    /// the slack of a time it read from `origin` to `seen_at`, after it
    /// kept step for an hour by `seen_at`, the most that start can be
    /// before `origin` by its reading.
    fn excuses(self, origin: i64, stamp: Stamp) -> Option<i64> {
        let first = self.from.max(origin);
        let last = self.through.min(stamp.seen_at);
        let is_read = (first + self.error - SLACK..=last + self.error + SLACK).contains(&stamp.ages_from);
        let is_held = self.qualified <= stamp.seen_at;
        (is_held && first <= last && is_read).then(|| (origin - first - self.error).max(0))
    }
}

impl Bar {
    /// For a job listed from `origin` (it completed or came back by Undo
    /// then), whose ageing start was seen written as `stamp`, removed at
    /// `now`, as the bar's last reading reads.
    pub fn allowance(&self, origin: i64, stamp: Option<Stamp>, now: i64) -> Allowance {
        let held = self.held();
        Allowance {
            ahead: ahead(&held, now, self.last()),
            behind: stamp.map_or(0, |stamp| behind(&held, origin, stamp)),
        }
    }
}

/// The largest error of a window ahead that kept step for an hour by `now`
/// and no later one superseded, but no more than the reading `now` is ahead:
/// a reading that corrects the clock, in its run or at a start behind it,
/// ends what it allows, and one further ahead leaves the time believed on it.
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

/// What the windows behind allow an ageing start seen written as `stamp`.
fn behind(held: &[Held], origin: i64, stamp: Stamp) -> i64 {
    held.iter()
        .filter(|window| window.error < 0)
        .filter_map(|window| window.excuses(origin, stamp))
        .max()
        .unwrap_or(0)
}
