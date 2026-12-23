//! What the seeds reach, counted as they run: the counts are the same on
//! every machine, so each block of seeds asserts the counts it reached as
//! lower bounds, and a generator or oracle that stops reaching them fails.

use std::ops::Add;
use std::time::Duration;

use super::bar::{Bar, Reading, SLACK};
use super::machine::Tracked;
use crate::support::history::EVERY;

/// The least gain an hour of the slow drift the generator draws: more
/// than the slack, so no reading of it keeps step for an hour.
pub const DRIFT: i64 = 130;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Coverage {
    /// Jobs removed under a policy of days.
    pub removals: u64,
    /// Of those, jobs that completed after a wrong wall clock was put right.
    pub after_correction: u64,
    /// Jobs whose ageing start was first seen written after they completed:
    /// at a hold.
    pub held: u64,
    /// Passes the oracle knows ran after a change: at a start, at a change
    /// of the policy, or `EVERY` of running time after a change.
    pub passes: u64,
    /// Seeds where the exception applies: a wrong clock kept step for an hour.
    pub excepted: u64,
    /// Seeds with a wrong clock where the exception does not apply.
    pub unexcepted: u64,
    /// Starts behind a reading the engine took at a completion, an Undo,
    /// or a count, with no pass, mark, or stop after it in its run.
    pub behind_unstored: u64,
    /// Removals under days while the wall clock gains or loses 130
    /// seconds an hour or more.
    pub drifting: u64,
    /// Removals under days once a wrong clock is right again, where the
    /// lateness bound of `settled.rs` applies.
    pub settled: u64,
    /// Jobs removed under days once a wall clock held ahead reads right.
    pub set_right: u64,
    /// Starts that go on with a window ahead short of an hour, M3's path.
    pub resumed_short: u64,
    /// Jobs listed from an earlier run and not yet ageing as a window
    /// behind keeps step for an hour, M6's path.
    pub held_behind: u64,
}

impl Add for Coverage {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self {
            removals: self.removals + other.removals,
            after_correction: self.after_correction + other.after_correction,
            held: self.held + other.held,
            passes: self.passes + other.passes,
            excepted: self.excepted + other.excepted,
            unexcepted: self.unexcepted + other.unexcepted,
            behind_unstored: self.behind_unstored + other.behind_unstored,
            drifting: self.drifting + other.drifting,
            settled: self.settled + other.settled,
            set_right: self.set_right + other.set_right,
            resumed_short: self.resumed_short + other.resumed_short,
            held_behind: self.held_behind + other.held_behind,
        }
    }
}

impl Coverage {
    /// Whether every count reaches `floor`'s.
    pub fn reaches(self, floor: Self) -> bool {
        let counts = |coverage: Self| {
            [
                coverage.removals,
                coverage.after_correction,
                coverage.held,
                coverage.passes,
                coverage.excepted,
                coverage.unexcepted,
                coverage.behind_unstored,
                coverage.drifting,
                coverage.settled,
                coverage.set_right,
                coverage.resumed_short,
                coverage.held_behind,
            ]
        };
        counts(self)
            .iter()
            .zip(counts(floor))
            .all(|(count, floor)| *count >= floor)
    }
}

/// What a removal under days happened during.
#[derive(Clone, Copy, Debug)]
pub struct During {
    /// The seconds an hour the wall clock gains.
    pub gain: i64,
    /// The clock is right again in this run, as `settled.rs` has it.
    pub is_settled: bool,
    /// A window ahead kept step for an hour, and the last reading is right.
    pub is_set_right: bool,
}

/// The counts one sequence reached so far, and what they are counted by.
#[derive(Debug, Default)]
pub struct Tally {
    pub coverage: Coverage,
    /// The true time a wrong wall clock was last put right.
    corrected_at: Option<i64>,
    has_wrong: bool,
    /// The running time of this run at the last change, and whether a
    /// pass is known to have run since.
    changed: Duration,
    has_passed: bool,
    /// The last reading, and whether a person's act took it.
    last: Option<(Reading, bool)>,
    /// The true time of this run's first reading.
    run_began: i64,
}

impl Tally {
    /// A download, an Undo, a change of the policy, or a start, at the
    /// running time `at` of its run.
    pub fn changed(&mut self, at: Duration) {
        self.changed = at;
        self.has_passed = false;
    }

    /// Whether a pass is known to have run since the last change, at the
    /// running time `at`, with `is_pass` when one surely ran now.
    pub fn is_passed(&mut self, at: Duration, is_pass: bool) -> bool {
        let is_passed = is_pass || at >= self.changed + EVERY;
        if is_passed && !self.has_passed {
            self.coverage.passes += 1;
            self.has_passed = true;
        }
        is_passed
    }

    /// A reading, `is_act` when a completion, an Undo, or a count took it.
    pub fn read(&mut self, reading: Reading, is_act: bool) {
        self.has_wrong |= reading.error().abs() > SLACK;
        if self.last.is_none_or(|(last, _)| last.run != reading.run) {
            self.run_began = reading.truth;
        }
        if let Some((last, was_act)) = self.last {
            let is_behind_start = reading.run != last.run && reading.wall < last.wall - SLACK;
            self.coverage.behind_unstored += u64::from(is_behind_start && was_act);
        }
        self.last = Some((reading, is_act));
    }

    /// The paths of M3 and M6 the last reading reached, by `bar`, with
    /// the jobs listed as it was taken.
    pub fn reached(&mut self, bar: &Bar, jobs: &[Tracked]) {
        self.coverage.resumed_short += u64::from(bar.is_resumed_short());
        if !bar.is_held_behind() {
            return;
        }
        let began = self.run_began;
        let waiting = jobs
            .iter()
            .filter(|job| job.stamped.is_none() && job.origin < began)
            .count();
        self.coverage.held_behind += u64::try_from(waiting).expect("a count");
    }

    /// The wall clock set at the true time `now`, from `was` to `is`
    /// seconds off.
    pub fn set(&mut self, now: i64, was: i64, is: i64) {
        if was.abs() > SLACK && is.abs() <= SLACK {
            self.corrected_at = Some(now);
        }
    }

    pub fn stamped(&mut self, job: &Tracked, now: i64) {
        self.coverage.held += u64::from(now > job.origin);
    }

    /// Jobs removed under days, `during` what.
    pub fn removed_by_days(&mut self, removed: &[Tracked], during: During) {
        let corrected_at = self.corrected_at;
        let is_after = |job: &&Tracked| corrected_at.is_some_and(|at| job.origin >= at);
        let count = u64::try_from(removed.len()).expect("a count");
        self.coverage.removals += count;
        self.coverage.drifting += count * u64::from(during.gain.abs() >= DRIFT);
        self.coverage.settled += count * u64::from(during.is_settled && self.has_wrong);
        self.coverage.set_right += count * u64::from(during.is_set_right);
        let after = removed.iter().filter(is_after).count();
        self.coverage.after_correction += u64::try_from(after).expect("a count");
    }

    /// The counts of the whole sequence, `is_excepted` when its exception
    /// applies.
    pub fn finish(&self, is_excepted: bool) -> Coverage {
        Coverage {
            excepted: u64::from(is_excepted),
            unexcepted: u64::from(self.has_wrong && !is_excepted),
            ..self.coverage
        }
    }
}
