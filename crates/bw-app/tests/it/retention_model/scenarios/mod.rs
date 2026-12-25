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

fn next_day(session: i64) -> Step {
    off(DAY - session, Boot::Kept)
}

fn step_clock(seconds: i64) -> Step {
    Step::Clock(Set::Step(seconds))
}

fn correct() -> Step {
    Step::Clock(Set::Correct)
}

fn passes(sequence: &Sequence) -> Vec<Removal> {
    match super::check(sequence) {
        Ok(outcome) => outcome.removals,
        Err(failure) => panic!("{failure}\n{sequence}"),
    }
}

fn stamps(sequence: &Sequence) -> Vec<Floored> {
    match super::run(sequence) {
        Ok(outcome) => outcome.stamps,
        Err(failure) => panic!("{failure}\n{sequence}"),
    }
}

fn removal(removals: &[Removal], place: u64) -> Option<Removal> {
    removals.iter().copied().find(|removal| removal.place == place)
}
