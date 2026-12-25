//! The wall clock is believed only once it has kept pace for [`HOLD`] with a clock that counts
//! through sleep, so a clock set wrong never makes jobs look old.

use std::time::Duration;

use crate::ports::Ageing;
use crate::time::Timestamp;

mod judge;
mod pending;
mod reading;
mod stored;
mod verdict;

use judge::Followed;
use pending::Pending;
pub use reading::Reading;
pub use stored::{LastRead, NotAMark, Stored, StoredAgeing, StoredHighest, StoredPending};
pub use verdict::{Verdict, Watch};

/// How far the wall clock may stray from the time that passed and still
/// keep pace: clock corrections and the seconds a pass takes stay within it.
pub const SLACK: Duration = Duration::from_secs(120);

pub const HOLD: Duration = Duration::from_secs(3_600);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TrustedTime {
    trusted: Option<Reading>,
    pending: Option<Pending>,
    lower: Option<Followed>,
    in_step: Option<Followed>,
    /// No job ages before it, so a clock behind it that is later set right never makes jobs look
    /// old.
    highest: Option<Timestamp>,
    owed: Option<Ageing>,
    has_held: bool,
    start_floor: Option<Timestamp>,
    is_read_lost: bool,
    last_read: Option<Timestamp>,
    /// The first reading is always watched: how long the engine was off is not known.
    has_read: bool,
}

impl TrustedTime {
    pub fn starting_from(stored: Stored, at: Duration) -> Self {
        let expected = stored.pending.map(|pending| pending.expected);
        Self {
            trusted: stored.seen.map(|wall| Reading { wall, at }),
            pending: stored.pending.map(Pending::stored),
            highest: stored.highest_floor(),
            owed: stored.ageing,
            start_floor: [expected, stored.seen, stored.read.time()]
                .into_iter()
                .flatten()
                .max(),
            is_read_lost: stored.read == LastRead::Unreadable,
            ..Self::default()
        }
    }

    /// A watch begun at a start behind the last is not stored: it watched nothing.
    pub fn stored(&self, at: Duration) -> Stored {
        Stored {
            seen: self.lower_bound(at),
            highest: self
                .highest
                .max(self.lower_bound(at))
                .map_or(StoredHighest::Absent, StoredHighest::At),
            pending: self.pending.and_then(|pending| pending.to_store(at)),
            ageing: self.owed,
            read: self.last_read.map_or(LastRead::Absent, LastRead::At),
        }
    }

    pub fn observe(&mut self, now: Reading, completions: u64) -> Verdict {
        let floor = self.lower_bound(now.at);
        if self.is_behind_start(now) {
            self.pending = None;
        }
        self.pending = self.pending.and_then(|pending| pending.follow(now, floor));
        let verdict = match self.pending {
            Some(pending) => self.watch(pending, now, completions),
            None => self.judge(now, completions),
        };
        self.highest = self.highest.max(self.lower_bound(now.at));
        self.has_read = true;
        self.last_read = Some(now.wall);
        verdict
    }

    /// `None` when that time is behind the highest beyond the slack, as the job may have completed
    /// well after it.
    pub fn ageing_start(&self, now: Reading) -> Option<Timestamp> {
        let is_held_in_step = self.has_held && self.pending.is_none();
        let trusted = self.trusted.filter(|_| is_held_in_step)?;
        let at = trusted
            .keeps_pace(now)
            .then(|| now.wall.min(trusted.expected(now.at)))?;
        if self.is_behind_highest(at) {
            return None;
        }
        Some(self.highest.map_or(at, |highest| highest.max(at)))
    }

    /// Counts marks too, so no job completing after a lost count is taken for one placed before a
    /// reading a hold ages from.
    pub fn highest_place(&self) -> u64 {
        let pending = self.pending.map(Pending::completions);
        let owed = self.owed.map(|owed| owed.through);
        let followed = [self.lower, self.in_step].map(|followed| followed.map(Followed::completions));
        [pending, owed]
            .into_iter()
            .chain(followed)
            .flatten()
            .max()
            .unwrap_or(0)
    }

    pub fn owed(&self) -> Option<Ageing> {
        self.owed
    }

    pub fn aged(&mut self, ageing: Ageing) {
        if self.owed == Some(ageing) {
            self.owed = None;
        }
    }

    fn is_behind_start(&self, now: Reading) -> bool {
        let slack = reading::slack_seconds();
        let is_first = !self.has_read;
        let is_behind_floor = self
            .start_floor
            .is_some_and(|floor| now.wall.0 < floor.0.saturating_sub(slack));
        is_first && (self.is_read_lost || is_behind_floor)
    }

    fn is_behind_highest(&self, time: Timestamp) -> bool {
        let slack = reading::slack_seconds();
        self.highest
            .is_some_and(|highest| time.0 < highest.0.saturating_sub(slack))
    }

    fn lower_bound(&self, at: Duration) -> Option<Timestamp> {
        self.trusted.map(|trusted| trusted.expected(at))
    }
}
