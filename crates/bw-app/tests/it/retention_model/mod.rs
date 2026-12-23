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
//! keeps step. A behind start later on breaks any window. A window is
//! *qualifying* once it kept step for HOLD of running time in all and is
//! not excluded, from the true time of the reading it did so at. A later
//! qualifying window *supersedes* it from the true time that one qualified.
//!
//! The allowance, per job, from the bar's readings and the true time
//! alone: no term reads a value the engine wrote. A job removed at true
//! time T may go no more than SLACK + ahead + behind before its days have
//! passed by the true time since its *origin*, when it completed or came
//! back by Undo. *Ahead* is the largest error ahead of a qualifying window
//! that began by T and that no later qualifying window superseded by T,
//! but no more than the last reading before T is ahead: a reading that
//! sets the clock right, in its run or at a start, ends what a window
//! ahead allows. *Behind* excuses only an ageing start written early, and
//! only one equal, within SLACK, to what a qualifying window behind read
//! at a moment from the origin (or the window's first reading, if later)
//! to the moment the start was first seen written (or the window's last
//! reading, if earlier), the window having qualified by then: what a clock
//! behind that the bar holds actually read while the job was listed. It is
//! then the origin less that window's reading at the first such moment, or
//! nothing. With no ageing start seen, behind is nothing; with no
//! qualifying wrong window the allowance is SLACK.
//!
//! The lateness bound once the clock is right again (`settled.rs`): from
//! the first reading of a run after which every reading of the run is
//! right and not excluded, a job listed then starts to age within 3 hours
//! 15 minutes awake after the later of its origin and that reading plus
//! the largest error ahead of a qualifying window, and goes by the first
//! pass after its days and SLACK from then, while the run lasts.
//!
//! The oracle asserts after every moment: in days, no job goes earlier
//! than its allowance permits, nor later than the bound above where it
//! applies; items keep exactly the newest by the order they completed in,
//! after every pass that must have run; `forever` removes nothing;
//! `history.countExpired` is what the pass a change of the policy runs
//! removes. While the wall clock reads the true time throughout, a job due
//! by the ordinary schedule of holds (see `live.rs`) goes at the pass
//! after.
//!
//! Seeds 1 to 500, each a sequence of 60 steps, in blocks of 50; a seed
//! that fails is printed with the shortest list of its steps that still
//! fails. Each block also asserts the coverage it reaches, in `FLOORS`.
//!
//! Mutations of `bw_core::trusted_time` this test kills, each applied
//! alone to the engine as it stands and reverted, with the seeds whose
//! removal failed the oracle (the first few) and the scenarios that failed:
//!
//! | | Mutation | Seeds | Scenarios |
//! |---|---|---|---|
//! | M1 | believe a forward jump at once | 1, 15, 17, 21, 22 (105 seeds) | w2, w3, a clock put right before a download, a clock stuck ahead, glitches and jumps, 7 more |
//! | M2 | hold after 10 minutes | 1, 4, 14, 15, 17 (114 seeds) | w2, w3, stood still, a clock put right before a download, 6 more |
//! | M3 | count the time off as running time at a resumed watch | 14, 134, 154, 177, 221 (16 seeds) | w3, restarts on a date set forward |
//! | M4 | no first reading of a run is taken as behind the last | 17, 29, 33, 48, 73 (19 seeds) | a start behind a reading a download took, a run behind the last, a clock stuck ahead, 1 more |
//! | M5 | re-anchor the trusted time on every reading in step | 1, 15, 21, 53, 67 (33 seeds) | w2 |
//! | M6 | the hold before 87119367: one behind the highest time owes the jobs placed before the run's first reading, at that time | 269, 494 (2 seeds) | a hold behind the highest time a run later |
//! | M7 | stamp a completion from the wall clock, accepted or not | 10, 13, 14, 18, 19 (140 seeds) | w1, w4, stood still, a firmware date after a wrong clock, 2 more |
//! | M8 | keep a stored watch's time across a start behind it | 17, 29, 31, 33, 48 (19 seeds) | a start behind a stored watch, a run behind the last, a clock stuck ahead, 1 more |
//! | M9 | do not follow a corrected clock down: keep the trusted time | 22, 34, 51, 61, 76 (22 seeds) | a clock believed ahead and set right |
//! | M10 | never hold the clock again after one wrong reading | 1, 8, 9, 15, 21 (81 seeds) | none |

mod allowance;
mod bar;
mod checks;
mod coverage;
mod generate;
mod live;
mod machine;
mod scenarios;
mod settled;
mod steps;
mod wall;

use coverage::Coverage;
use machine::Machine;
use steps::Sequence;

const LENGTH: usize = 60;

/// A job the engine removed: its place, the true time it was listed from,
/// and the true time it was gone at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Removal {
    pub place: u64,
    pub origin: i64,
    pub at: i64,
}

/// What a sequence reached, and the jobs the engine removed.
#[derive(Debug)]
struct Outcome {
    coverage: Coverage,
    removals: Vec<Removal>,
}

/// Runs `sequence` on a runtime of its own, so nothing of one outlives it;
/// says what it reached.
fn check(sequence: &Sequence) -> Result<Outcome, String> {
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
        })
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
    let floor = FLOORS[block];
    assert!(
        reached.reaches(floor),
        "seeds {first} to {} reached {reached:?}, short of {floor:?}",
        first + 49
    );
}

/// What each block of 50 seeds reaches on this engine, exactly: the
/// counts are deterministic, so these are lower bounds with no margin.
/// Each keeps a path reached, in order: removals under days, where an
/// early one shows; removals after a correction, B3's delay; holds that
/// write ageing starts late; passes, which the items and schedule checks
/// need; seeds on each side of the bar's exception; starts behind a
/// reading an act took, B2's crash; removals as the clock drifts, M5's
/// path; removals once the clock is right again after a wrong one, the
/// lateness bound's; and removals once a clock held ahead reads right,
/// M9's.
const FLOORS: [Coverage; 10] = [
    floor([291, 47, 368, 1029, 14, 28, 19, 25, 180, 36]),
    floor([277, 45, 331, 959, 18, 21, 24, 17, 144, 24]),
    floor([300, 35, 379, 1053, 13, 24, 8, 27, 159, 51]),
    floor([271, 64, 301, 967, 18, 21, 10, 54, 121, 22]),
    floor([291, 59, 402, 1006, 18, 23, 9, 23, 176, 55]),
    floor([287, 81, 392, 1016, 18, 28, 9, 41, 168, 15]),
    floor([208, 27, 402, 1030, 9, 31, 18, 3, 112, 7]),
    floor([337, 76, 425, 990, 21, 21, 7, 37, 185, 30]),
    floor([273, 42, 378, 1006, 19, 23, 15, 34, 151, 29]),
    floor([238, 47, 388, 992, 25, 17, 10, 19, 101, 30]),
];

/// A floor from its counts, in the order of [`Coverage`]'s fields.
const fn floor(counts: [u64; 10]) -> Coverage {
    let [
        removals,
        after_correction,
        held,
        passes,
        excepted,
        unexcepted,
        behind_unstored,
        drifting,
        settled,
        set_right,
    ] = counts;
    Coverage {
        removals,
        after_correction,
        held,
        passes,
        excepted,
        unexcepted,
        behind_unstored,
        drifting,
        settled,
        set_right,
    }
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
