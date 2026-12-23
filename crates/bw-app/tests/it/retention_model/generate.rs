//! Sequences drawn from a seed, by a small generator of our own, so a
//! seed names the same sequence on every machine.

use std::time::Duration;

use bw_core::retention::Retention;

use super::steps::{Boot, Ending, Sequence, Set, Step};
use crate::support::history::DAY;

mod attacks;
mod shapes;

const MINUTE: u64 = 60;
const HOUR: u64 = 3_600;

/// SplitMix64.
pub struct Draw(u64);

impl Draw {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        mixed ^ (mixed >> 31)
    }

    /// A number from `low` to `high`, both included.
    fn between(&mut self, low: u64, high: u64) -> u64 {
        low + self.next() % (high - low + 1)
    }

    fn signed(&mut self, low: u64, high: u64) -> i64 {
        let size = i64::try_from(self.between(low, high)).expect("small");
        if self.next().is_multiple_of(2) {
            size
        } else {
            -size
        }
    }

    fn pick<T: Copy>(&mut self, choices: &[T]) -> T {
        let count = u64::try_from(choices.len()).expect("small");
        let index = usize::try_from(self.next() % count).expect("small");
        choices[index]
    }

    fn chance(&mut self, percent: u64) -> bool {
        self.next() % 100 < percent
    }
}

/// The sequence `seed` names: `length` steps. Most mix every kind of step,
/// the wall clock correct throughout in about a third of those; the rest
/// follow one of the attacks of [`attacks`], assigned by the seed or drawn
/// on a stream of its own, so a mixed seed names the same sequence as
/// before they were added.
pub fn sequence(seed: u64, length: usize) -> Sequence {
    let mut choice = Draw::new(seed ^ attacks::STREAM);
    let attack = attacks::Attack::assigned(seed).or_else(|| attacks::Attack::drawn(&mut choice));
    match attack {
        Some(attack) => attack.sequence(&mut Draw::new(seed), length),
        None => mixed(seed, length),
    }
}

fn mixed(seed: u64, length: usize) -> Sequence {
    let mut draw = Draw::new(seed);
    let is_correct = draw.chance(35);
    let seen_lag = match draw.between(0, 3) {
        0 => None,
        1 => Some(0),
        2 => Some(i64::try_from(draw.between(MINUTE, 2 * HOUR)).expect("small")),
        _ => Some(DAY),
    };
    let start_error = match draw.between(0, 9) {
        _ if is_correct => 0,
        0 => draw.signed(3 * MINUTE, 40 * 86_400),
        _ => 0,
    };
    let stored = (0..draw.between(0, 4))
        .map(|_| i64::try_from(draw.between(HOUR, 4 * 86_400)).expect("small"))
        .collect();
    let policy = policy(&mut draw);
    let steps = (0..length).map(|_| step(&mut draw, is_correct)).collect();
    Sequence {
        seen_lag,
        start_error,
        stored,
        policy,
        steps,
    }
}

fn policy(draw: &mut Draw) -> Retention {
    match draw.between(0, 9) {
        0 => Retention::Forever,
        1 | 2 => Retention::Items(u32::try_from(draw.between(1, 5)).expect("small")),
        3..=6 => Retention::Days(1),
        _ => Retention::Days(u32::try_from(draw.between(2, 7)).expect("small")),
    }
}

fn step(draw: &mut Draw, is_correct: bool) -> Step {
    match draw.between(0, 99) {
        0..=29 => Step::Run(run_length(draw)),
        30..=33 => Step::Sleep(Duration::from_secs(draw.between(MINUTE, 12 * HOUR))),
        34..=51 => Step::Download,
        52..=55 => Step::RemoveAndUndo(usize::try_from(draw.between(0, 9)).expect("small")),
        56..=71 => restart(draw, is_correct),
        72..=93 if !is_correct => Step::Clock(set(draw)),
        72..=93 => Step::Run(run_length(draw)),
        _ => Step::Policy(policy(draw)),
    }
}

fn run_length(draw: &mut Draw) -> Duration {
    let seconds = match draw.between(0, 9) {
        0..=3 => draw.between(1, 20 * MINUTE),
        4..=7 => draw.between(20 * MINUTE, 90 * MINUTE),
        _ => draw.between(90 * MINUTE, 5 * HOUR),
    };
    Duration::from_secs(seconds)
}

fn restart(draw: &mut Draw, is_correct: bool) -> Step {
    let ending = draw.pick(&[Ending::Stop, Ending::Stop, Ending::Crash]);
    let off = match draw.between(0, 3) {
        0 => draw.between(1, 10 * MINUTE),
        1 => draw.between(10 * MINUTE, 6 * HOUR),
        2 => draw.between(6 * HOUR, 30 * HOUR),
        _ => draw.between(30 * HOUR, 6 * 86_400),
    };
    let boot = if is_correct || draw.chance(70) {
        Boot::Kept
    } else {
        draw.pick(&[Boot::FlatBattery, Boot::StoodStill])
    };
    let off = Duration::from_secs(off);
    Step::Restart { ending, off, boot }
}

fn set(draw: &mut Draw) -> Set {
    match draw.between(0, 9) {
        0..=2 => Set::Correct,
        3..=5 => Set::Step(draw.signed(3 * MINUTE, 12 * HOUR)),
        6 => Set::Step(draw.signed(2 * 86_400, 30 * 86_400)),
        7 => Set::Step(draw.signed(1, 2 * MINUTE)),
        _ => Set::Gain(draw.signed(10, 500)),
    }
}
