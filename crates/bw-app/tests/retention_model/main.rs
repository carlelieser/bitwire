//! A model-based test of `history.retention` (FEATURES F-3.4): sequences
//! of steps drive the real engine through the retention tests' harness (a
//! manual clock that counts through sleep, the wall clock set apart from
//! it, restarts on the stored state), and an oracle that keeps the true
//! time checks what the engine removes after every moment it acts at.
//!
//! Definitions, as F-3.4 has them. SLACK is 2 minutes and HOLD an hour.
//! A *reading* is the wall clock as the engine takes it in, at a pass, a
//! mark, or a stop; its *error* is its wall time less the true time. A
//! later reading of the same run *keeps step* with an earlier one when it
//! is within SLACK of the earlier wall time plus the running time between,
//! on the clock that counts through sleep. A run's first reading is
//! *behind* the last when it reads more than SLACK before the wall time the
//! last reading of the run before expected; until a reading of the run has
//! kept step, one off the run's first is checked against that time the
//! same way. A reading *kept step for an hour* once readings kept step with
//! it, run by run, each later run's first not behind the last, for HOLD of
//! running time in all. The exception (the bar's): a reading wrong by more
//! than SLACK kept step for an hour, unless its error began at a start
//! behind the last reading of a run whose clock was right (a stale time
//! restored at boot), with no step of more than SLACK between.
//!
//! The oracle asserts after every moment: in days, no job goes more than
//! SLACK plus the largest errors ahead and behind of the readings that
//! kept step for an hour before it earlier than its days by the true time
//! since it completed or came back by Undo (with no exception, and a clock
//! never off, that is SLACK); items keep exactly the newest by the order
//! they completed in; `forever` removes nothing; `history.countExpired` is
//! what the pass a change of the policy runs removes. While the wall clock
//! reads the true time throughout, a job due by the ordinary schedule of
//! holds (see `live.rs`) goes at the pass after.

#[path = "../support/mod.rs"]
mod support;

mod bar;
mod checks;
mod live;
mod machine;
mod scenarios;
mod steps;
mod wall;

use machine::Machine;
use steps::Sequence;

/// Runs `sequence` on a runtime of its own, so nothing of one outlives it.
fn check(sequence: &Sequence) -> Result<(), String> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .start_paused(true)
        .build()
        .expect("a runtime");
    runtime.block_on(async {
        let mut machine = Machine::begin(sequence).await.map_err(|error| format!("at start: {error}"))?;
        for (index, step) in sequence.steps.iter().enumerate() {
            let at = machine.truth();
            machine
                .step(*step)
                .await
                .map_err(|error| format!("step {index} ({step}), true time {at}: {error}"))?;
        }
        Ok(())
    })
}
