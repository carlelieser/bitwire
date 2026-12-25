//! A model-based test of `history.retention`: seeded sequences drive the real
//! engine, and an oracle that keeps the true time checks what it removes.

mod allowance;
mod bar;
mod checks;
mod coverage;
mod floors;
mod generate;
mod highest;
mod live;
mod machine;
mod scenarios;
mod settled;
mod steps;
mod wall;

use coverage::Coverage;
use highest::Floored;
use machine::Machine;
use steps::Sequence;

const LENGTH: usize = 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Removal {
    pub place: u64,
    pub origin: i64,
    pub at: i64,
}

#[derive(Debug)]
struct Outcome {
    coverage: Coverage,
    removals: Vec<Removal>,
    stamps: Vec<Floored>,
}

fn check(sequence: &Sequence) -> Result<Outcome, String> {
    let outcome = run(sequence)?;
    highest::check(&outcome.stamps)?;
    Ok(outcome)
}

/// A runtime of its own, so nothing of one sequence outlives it.
fn run(sequence: &Sequence) -> Result<Outcome, String> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .start_paused(true)
        .build()
        .expect("a runtime");
    runtime.block_on(async {
        let mut machine = Machine::begin(sequence)
            .await
            .map_err(|error| format!("at start: {error}"))?;
        for (index, step) in sequence.steps.iter().enumerate() {
            let at = machine.truth();
            machine
                .step(*step)
                .await
                .map_err(|error| format!("step {index} ({step}), true time {at}: {error}"))?;
        }
        Ok(Outcome {
            coverage: machine.tally.finish(machine.bar.is_excepted()),
            removals: machine.removals,
            stamps: machine.highest.into_stamps(),
        })
    })
}

fn shrink(sequence: &Sequence) -> (Sequence, String) {
    let mut shortest = sequence.clone();
    let mut failure = check(&shortest).expect_err("fails");
    let mut index = shortest.steps.len();
    while index > 0 {
        index -= 1;
        let mut shorter = shortest.clone();
        shorter.steps.remove(index);
        if let Err(error) = check(&shorter) {
            shortest = shorter;
            failure = error;
            index = index.min(shortest.steps.len());
        }
    }
    (shortest, failure)
}

fn check_seeds(block: usize) {
    let first = u64::try_from(block * 50 + 1).expect("a seed");
    let mut reached = Coverage::default();
    let failed: Vec<String> = (first..first + 50)
        .filter_map(|seed| {
            let sequence = generate::sequence(seed, LENGTH);
            match check(&sequence) {
                Ok(outcome) => {
                    reached = reached + outcome.coverage;
                    None
                }
                Err(_) => {
                    let (shortest, failure) = shrink(&sequence);
                    Some(format!("seed {seed}: {failure}\n{shortest}"))
                }
            }
        })
        .collect();
    assert!(
        failed.is_empty(),
        "{} seeds failed:\n{}",
        failed.len(),
        failed.join("\n")
    );
    let floor = floors::FLOORS[block];
    assert!(
        reached.reaches(floor),
        "seeds {first} to {} reached {reached:?}, short of {floor:?}",
        first + 49
    );
}

#[test]
fn seeds_1_to_50() {
    check_seeds(0);
}

#[test]
fn seeds_51_to_100() {
    check_seeds(1);
}

#[test]
fn seeds_101_to_150() {
    check_seeds(2);
}

#[test]
fn seeds_151_to_200() {
    check_seeds(3);
}

#[test]
fn seeds_201_to_250() {
    check_seeds(4);
}

#[test]
fn seeds_251_to_300() {
    check_seeds(5);
}

#[test]
fn seeds_301_to_350() {
    check_seeds(6);
}

#[test]
fn seeds_351_to_400() {
    check_seeds(7);
}

#[test]
fn seeds_401_to_450() {
    check_seeds(8);
}

#[test]
fn seeds_451_to_500() {
    check_seeds(9);
}
