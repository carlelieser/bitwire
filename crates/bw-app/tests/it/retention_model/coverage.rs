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
    pub removals: u64,
    pub after_correction: u64,
    pub held: u64,
    pub passes: u64,
    pub excepted: u64,
    pub unexcepted: u64,
    pub behind_unstored: u64,
    pub drifting: u64,
    pub settled: u64,
    pub set_right: u64,
    pub resumed_short: u64,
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

#[derive(Clone, Copy, Debug)]
pub struct During {
    pub gain: i64,
    pub is_settled: bool,
    pub is_set_right: bool,
}

#[derive(Debug, Default)]
pub struct Tally {
    pub coverage: Coverage,
    corrected_at: Option<i64>,
    has_wrong: bool,
    changed: Duration,
    has_passed: bool,
    last: Option<(Reading, bool)>,
    run_began: i64,
}

impl Tally {
    pub fn changed(&mut self, at: Duration) {
        self.changed = at;
        self.has_passed = false;
    }

    pub fn is_passed(&mut self, at: Duration, is_pass: bool) -> bool {
        let is_passed = is_pass || at >= self.changed + EVERY;
        if is_passed && !self.has_passed {
            self.coverage.passes += 1;
            self.has_passed = true;
        }
        is_passed
    }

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

    pub fn set(&mut self, now: i64, was: i64, is: i64) {
        if was.abs() > SLACK && is.abs() <= SLACK {
            self.corrected_at = Some(now);
        }
    }

    pub fn stamped(&mut self, job: &Tracked, now: i64) {
        self.coverage.held += u64::from(now > job.origin);
    }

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

    pub fn finish(&self, is_excepted: bool) -> Coverage {
        Coverage {
            excepted: u64::from(is_excepted),
            unexcepted: u64::from(self.has_wrong && !is_excepted),
            ..self.coverage
        }
    }
}
