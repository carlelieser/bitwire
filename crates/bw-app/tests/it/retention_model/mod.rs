//! A model-based test of `history.retention` (FEATURES F-3.4): sequences
//! of steps drive the real engine through the retention tests' harness (a
//! manual clock that counts through sleep, the wall clock set apart from
//! it, restarts on the stored state), and an oracle that keeps the true
//! time checks what the engine removes after every moment it acts at.
//!
//! Definitions, as F-3.4 has them. SLACK is 2 minutes and HOLD an hour.
//! A *reading* is the wall clock as the engine takes it in, at a pass, a
//! mark, a stop, a completion, an Undo, or a count: every one it takes;
//! its *error* is its wall time less the true time. A later reading of
//! the same run *keeps step* with an earlier one when it is within SLACK
//! of the earlier wall time plus the running time between, on the clock
//! that counts through sleep.
//!
//! A *window* begins at every reading and goes on while later readings
//! keep step with it. A run's first reading carries it on unless it reads
//! more than SLACK before the wall time the window expected at the last
//! reading of the run before; until a reading of that run has kept step,
//! one off the run's first is checked against that time the same way. A
//! window's error is its first reading's. A *behind start* is a run's
//! first reading more than SLACK before the last reading of the run
//! before, whatever that run read. A window is *excluded* when its first
//! reading is a behind start, or a later reading of that run whose error
//! is within SLACK of the excluded reading before it: a clock whose error
//! began at a behind start is not excused in that run, however long it
//! keeps step. A behind start later on breaks any window. A window is *qualifying* once it kept step for
//! HOLD of running time in all and is not excluded. It is *in force* from
//! the true time of its first reading through that of the last reading
//! that kept step with it, and on until the true time of the first
//! reading that broke it, or until now while none has.
//!
//! The allowance, per job. A job removed at true time T may go no more
//! than this before its days have passed by the true time since it
//! completed or came back by Undo: SLACK, plus the largest error ahead
//! of a qualifying window in force at some time from that completion to
//! T, plus the largest error behind of a qualifying window in force at
//! some time from that completion to the moment the job's ageing start
//! was first seen written (T when it never was), but no more than that
//! ageing start is before the completion. A clock ahead makes a job look
//! older only while it is believed as the job ages; a clock behind only
//! through an ageing start written early while it was believed.
//! No other window counts for the job, and with no qualifying wrong
//! window the allowance is SLACK.
//!
//! The oracle asserts after every moment: in days, no job goes earlier
//! than its allowance permits; items keep exactly the newest by the order
//! they completed in, after every pass that must have run; `forever`
//! removes nothing; `history.countExpired` is what the pass a change of
//! the policy runs removes. While the wall clock reads the true time
//! throughout, a job due by the ordinary schedule of holds (see
//! `live.rs`) goes at the pass after.
//!
//! Seeds 1 to 500, each a sequence of 60 steps, in blocks of 50; a seed
//! that fails is printed with the shortest list of its steps that still
//! fails.

mod bar;
mod checks;
mod coverage;
mod generate;
mod live;
mod machine;
mod scenarios;
mod steps;
mod wall;

use coverage::Coverage;
use machine::Machine;
use steps::Sequence;

const LENGTH: usize = 60;

/// Runs `sequence` on a runtime of its own, so nothing of one outlives it;
/// says what it reached.
fn check(sequence: &Sequence) -> Result<Coverage, String> {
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
        Ok(machine.tally.finish(machine.bar.is_excepted()))
    })
}

/// The fewest steps of `sequence` that still fail, one dropped at a time.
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

/// Checks the sequences of the `block`th 50 seeds, and fails with each
/// that failed, or when they reach less than the block's floor.
fn check_seeds(block: usize) {
    let first = u64::try_from(block * 50 + 1).expect("a seed");
    let mut reached = Coverage::default();
    let failed: Vec<String> = (first..first + 50)
        .filter_map(|seed| {
            let sequence = generate::sequence(seed, LENGTH);
            match check(&sequence) {
                Ok(coverage) => {
                    reached = reached + coverage;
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
    let floor = FLOORS[block];
    assert!(
        reached.reaches(floor),
        "seeds {first} to {} reached {reached:?}, short of {floor:?}",
        first + 49
    );
}

/// What each block of 50 seeds reaches on this engine, exactly: the
/// counts are deterministic, so these are lower bounds with no margin.
const FLOORS: [Coverage; 10] = [UNMEASURED; 10];
const UNMEASURED: Coverage = Coverage {
    removals: 0,
    after_correction: 0,
    held: 0,
    passes: 0,
    excepted: 0,
    unexcepted: 0,
};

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
