//! Hand-written sequences: each scenario of the retention_* tests and of
//! the review findings, under the same oracle as the generated ones.

use std::time::Duration;

use bw_core::retention::Retention;

use super::Removal;
use super::highest::Floored;
use super::steps::{Boot, Ending, Sequence, Set, Step};
use crate::support::history::DAY;

mod brief;
mod clock;
mod readings;
mod sessions;

const MINUTE: i64 = 60;
const HOUR: i64 = 3_600;

/// A start after a run that stopped on time, the clock right.
fn begin(policy: Retention, steps: Vec<Step>) -> Sequence {
    Sequence {
        seen_lag: Some(0),
        start_error: 0,
        stored: Vec::new(),
        policy,
        steps,
    }
}

fn days(count: u32) -> Retention {
    Retention::Days(count)
}

fn minutes(count: i64) -> Step {
    Step::Run(seconds(count * MINUTE))
}

fn hours(count: i64) -> Step {
    Step::Run(seconds(count * HOUR))
}

fn seconds(count: i64) -> Duration {
    Duration::from_secs(u64::try_from(count).expect("a length"))
}

fn asleep(length: i64) -> Step {
    Step::Sleep(seconds(length))
}

/// A stop, the machine off for `off` seconds, and a boot.
fn off(length: i64, boot: Boot) -> Step {
    Step::Restart {
        ending: Ending::Stop,
        off: seconds(length),
        boot,
    }
}

fn crash(length: i64) -> Step {
    Step::Restart {
        ending: Ending::Crash,
        off: seconds(length),
        boot: Boot::Kept,
    }
}

/// The next day's session, `session` seconds after the last began.
fn next_day(session: i64) -> Step {
    off(DAY - session, Boot::Kept)
}

fn step_clock(seconds: i64) -> Step {
    Step::Clock(Set::Step(seconds))
}

fn correct() -> Step {
    Step::Clock(Set::Correct)
}

/// Fails with the oracle's finding unless `sequence` passes; says what
/// the engine removed.
fn passes(sequence: &Sequence) -> Vec<Removal> {
    match super::check(sequence) {
        Ok(outcome) => outcome.removals,
        Err(failure) => panic!("{failure}\n{sequence}"),
    }
}

/// The ageing starts the engine wrote under `sequence`, each with the
/// floor on `history.highest` the oracle knew as it was first seen; fails
/// with any other finding of the oracle.
fn stamps(sequence: &Sequence) -> Vec<Floored> {
    match super::run(sequence) {
        Ok(outcome) => outcome.stamps,
        Err(failure) => panic!("{failure}\n{sequence}"),
    }
}

/// The removal of the job at `place`, if the engine removed it.
fn removal(removals: &[Removal], place: u64) -> Option<Removal> {
    removals.iter().copied().find(|removal| removal.place == place)
}
