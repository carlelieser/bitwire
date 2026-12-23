//! The time the history ages by (FEATURES F-3.4): the wall clock, aged by
//! while it keeps pace with the time that passed on a clock that counts
//! through sleep, and believed only at a hold. In step means within [`SLACK`] of what a reading expects
//! after the time since it; the lower bound is the trusted time plus the
//! running time since it was believed. Each pass, each mark while a
//! reading is watched, and each stop takes in a reading, with the last
//! place in the completion order handed out before it was read, by these
//! rules. Each reading the engine acts on, these and those of a
//! completion, an Undo, and a count, is stored as the last reading in the
//! write of what it stamps:
//!
//! | Belief before                   | The reading                         | Belief after; what the history ages by |
//! |---------------------------------|-------------------------------------|----------------------------------------|
//! | nothing trusted, no watch       | any                                 | watch it from nothing; nothing ages    |
//! | no watch, no reading yet in this run | any                            | watch it from nothing; age by the lower bound |
//! | no reading yet in this run, the reading behind the last run's floor beyond the slack: the latest of a stored watch's next expected time, the trusted time as it ended, and the last reading it took at a pass, a mark, a stop, a completion, an Undo, or a count; or that last reading stored and unreadable | any | watch it from nothing, never adding running time while readings of this run are in step with it; age by the lower bound |
//! | watch begun at a start behind the last run's last reading | in step with it | add nothing; age by the lower bound; a stop stores no watch, so the next start not behind the last reading watches its own from nothing |
//! | watch begun at a start behind the last run's last reading | off it | as a watch begun in this run |
//! | trusted, no watch, read in this run | in step                         | age by it, or by the trusted time where that is earlier; stop following down; follow it in step from it, unless already followed from an earlier reading it is in step with |
//! | trusted, no watch, read in this run | behind beyond the slack         | stop following in step; follow it down: age by it, and follow it from this reading unless already followed from one it is in step with |
//! | trusted, no watch, read in this run | ahead beyond the slack          | stop following in step and down; watch it from nothing; age by the lower bound |
//! | watch the last run stored       | not behind the last run's floor beyond the slack | resume it from this reading with its watched time |
//! | watch the last run stored       | behind the last run's floor beyond the slack | drop it; take the reading as with no watch |
//! | watch read in this run          | in step with it                     | add the running time since; age by the lower bound |
//! | watch resumed, not yet credited by an in-step reading in this run | off it | as a watch the last run stored: resume it from this reading with its watched time, or drop it |
//! | watch begun in this run, or credited by an in-step reading in this run | ahead of it beyond the slack, or behind it and not ahead of the lower bound beyond the slack | drop it; take the reading as with no watch |
//! | watch begun in this run, or credited by an in-step reading in this run | behind it beyond the slack, and ahead of the lower bound beyond the slack or nothing trusted | watch it from nothing, keeping the place in the completion order the watch began at; age by the lower bound |
//! | watch whose time reaches [`HOLD`] | in step with it, crediting the running time since | hold: believe its first reading plus the running time watched, or the time the reading it goes on from expects where that is earlier, never the reading now; then take the reading as with no watch |
//! | watch the last run stored whose time had reached [`HOLD`] | the run's first reading, not behind its expected time beyond the slack | hold as above; a hold on a run's first reading starts a new watch at once: watch the reading from nothing; age by the lower bound |
//! | followed down for [`HOLD`] of running time | in step with where it was followed from | hold: believe the reading |
//! | followed in step for [`HOLD`] of running time | in step with where it was followed from | hold: believe where it was followed from plus the running time since, or the reading where that is earlier; follow it in step anew from this reading |
//!
//! A hold owes the jobs placed in the completion order up to the place
//! handed out as its reading was first watched or followed, and not yet
//! ageing, an ageing start: the time it believes, or the highest time ever
//! believed, or the job's own completion time, whichever is latest. Jobs
//! placed later, as while a watch was under way, wait for the next hold.
//! A hold that believes a time behind the highest time ever believed
//! beyond the slack owes nothing. What a hold owes is stored until it is written. A job that
//! completes starts to age at once only while a hold not behind the
//! highest time ever believed beyond the slack, whose reading kept pace
//! with the time it believes, and not of a watch a start found stored, was
//! reached in this run, no
//! reading is watched, and the wall clock is in step with the trusted
//! time: at the wall clock, never later than the trusted time nor earlier
//! than the highest time ever believed or its own completion time, and
//! not at all when that time is behind the highest beyond the slack. A
//! hold reached is not forgotten within the run. Neither a reading followed
//! down nor one followed in step is stored: a restart forgets it, so its
//! hour must pass within one run.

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

/// How much running time a wall clock reading is watched or followed for
/// before it is held.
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
    lower: Option<Followed>,
    /// A reading in step with `trusted`, held once the wall clock has kept
    /// pace with it for [`HOLD`].
    in_step: Option<Followed>,
    /// The highest trusted time ever believed: no job starts to age before
    /// it, so a wall clock behind it, believed for a while and then set
    /// right, never makes the jobs that completed meanwhile look old.
    highest: Option<Timestamp>,
    /// The ageing starts the holds owe, until they are written.
    owed: Option<Ageing>,
    /// A hold was reached in this run that believes a time not behind
    /// `highest` and that its reading kept pace with; never cleared within
    /// it.
    has_held: bool,
    /// The wall time the last run's last reading expected as this run
    /// began: the latest of the watched reading's next expected time, the
    /// trusted time as it ended, and the last reading it took and acted on.
    start_floor: Option<Timestamp>,
    /// The last run's last reading is stored but cannot be read: this
    /// run's first reading is taken as behind it.
    is_read_lost: bool,
    /// The last reading taken in this run, stored as the next start's floor.
    last_read: Option<Timestamp>,
    /// A reading was taken in this run: the first is always watched, as
    /// the time the engine was off is not known, so a clock that stood
    /// still while it was off reads in step with the belief stored.
    has_read: bool,
}

impl TrustedTime {
    /// Belief at start, from what the last run stored, as of `at`.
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

    /// What to store at `at`, so the next start goes on from here. A watch
    /// begun at a start behind the last is not stored: it watched nothing,
    /// and the next start, not behind the last reading, watches its own
    /// first reading from nothing.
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

    /// Takes in a reading of the wall clock, read after `completions` was
    /// the last place in the completion order handed out, and says what
    /// to age by.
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

    /// When a job that completes at `now` starts to age: while a hold was
    /// reached in this run, no reading is watched, and `now` is in step
    /// with the trusted time, the wall clock, never later than the trusted
    /// time nor earlier than the highest time ever believed. `None`
    /// otherwise, or when that time is behind the highest time ever
    /// believed beyond the slack: the job may have completed well after
    /// it, so it waits for the next hold that begins after it.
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

    /// The highest place in the completion order the belief notes, in its
    /// marks or its readings: an order that goes on after a lost count
    /// goes on after it too, so no job that completes then is taken for
    /// one placed before a reading a hold ages from.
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

    /// The ageing starts the holds owe and that are not written yet.
    pub fn owed(&self) -> Option<Ageing> {
        self.owed
    }

    /// Notes that `ageing` is written in full; a later hold's stays owed.
    pub fn aged(&mut self, ageing: Ageing) {
        if self.owed == Some(ageing) {
            self.owed = None;
        }
    }

    /// Whether `now` is this run's first reading and behind the time the
    /// last run's last reading expected beyond the slack, or that reading
    /// cannot be read.
    fn is_behind_start(&self, now: Reading) -> bool {
        let slack = reading::slack_seconds();
        let is_first = !self.has_read;
        let is_behind_floor = self
            .start_floor
            .is_some_and(|floor| now.wall.0 < floor.0.saturating_sub(slack));
        is_first && (self.is_read_lost || is_behind_floor)
    }

    /// Whether `time` is behind the highest time ever believed beyond the slack.
    fn is_behind_highest(&self, time: Timestamp) -> bool {
        let slack = reading::slack_seconds();
        self.highest
            .is_some_and(|highest| time.0 < highest.0.saturating_sub(slack))
    }

    fn lower_bound(&self, at: Duration) -> Option<Timestamp> {
        self.trusted.map(|trusted| trusted.expected(at))
    }
}
