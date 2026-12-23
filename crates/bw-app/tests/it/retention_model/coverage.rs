//! What the seeds reach, counted as they run: the counts are the same on
//! every machine, so each block of seeds asserts the counts it reached as
//! lower bounds, and a generator or oracle that stops reaching them fails.

use std::ops::Add;
use std::time::Duration;

use super::bar::{Reading, SLACK};
use super::machine::Tracked;
use crate::support::history::EVERY;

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
            ]
        };
        counts(self)
            .iter()
            .zip(counts(floor))
            .all(|(count, floor)| *count >= floor)
    }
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

    pub fn read(&mut self, reading: Reading) {
        self.has_wrong |= reading.error().abs() > SLACK;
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

    pub fn removed_by_days(&mut self, removed: &[Tracked]) {
        let corrected_at = self.corrected_at;
        let is_after = |job: &&Tracked| corrected_at.is_some_and(|at| job.origin >= at);
        self.coverage.removals += u64::try_from(removed.len()).expect("a count");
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
