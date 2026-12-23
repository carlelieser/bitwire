//! A model-based test of removal, Undo, and the runs beside them
//! (ARCHITECTURE §9.2): seeded sequences of steps over a small world, each
//! checked after every step against the store, the disk, and an oracle.
//! Each sequence runs on a runtime of its own with time paused and the
//! engine on a manual clock, so a seed replays the same sequence.

mod calls;
mod describe;
mod draws;
mod invariants;
mod model;
mod oracle;
mod protocol;
mod replies;
mod rng;
mod steps;
mod world;

use std::panic::AssertUnwindSafe;
use std::sync::{Arc, Mutex};

/// Sequences per test; the tests run seeds `0..4 * SEQUENCES` between them.
const SEQUENCES: u64 = 75;

/// One sequence on a runtime of its own; the failure names the seed.
fn sequence(seed: u64) -> Result<(), String> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .start_paused(true)
        .build()
        .expect("runtime");
    let log = Arc::new(Mutex::new(Vec::new()));
    let run = AssertUnwindSafe(|| runtime.block_on(model::run(seed, Arc::clone(&log))));
    let outcome = std::panic::catch_unwind(run).unwrap_or_else(|panic| Err(panicked(&*panic)));
    let steps = log.lock().map(|steps| steps.clone()).unwrap_or_default();
    outcome.map_err(|failure| {
        let listed: Vec<String> = steps
            .iter()
            .enumerate()
            .map(|(n, step)| format!("  {n}: {step}"))
            .collect();
        format!(
            "seed {seed}, after step {}: {failure}\n{}",
            steps.len().saturating_sub(2),
            listed.join("\n")
        )
    })
}

fn panicked(panic: &(dyn std::any::Any + Send)) -> String {
    let text = panic.downcast_ref::<String>().cloned();
    let text = text.or_else(|| panic.downcast_ref::<&str>().map(|text| (*text).to_owned()));
    format!("panicked: {}", text.unwrap_or_default())
}

/// Runs the sequences of the `part`th quarter of the seeds; every failure
/// is listed with its seed, then each with its steps.
fn run_part(part: u64) {
    let seeds = part * SEQUENCES..(part + 1) * SEQUENCES;
    let failures: Vec<String> = seeds.filter_map(|seed| sequence(seed).err()).collect();
    let heads: Vec<&str> = failures
        .iter()
        .map(|failure| failure.lines().next().unwrap_or(""))
        .collect();
    assert!(
        failures.is_empty(),
        "{} of {SEQUENCES} sequences failed:\n{}\n\n{}",
        failures.len(),
        heads.join("\n"),
        failures.join("\n\n")
    );
}

#[test]
fn removals_keep_every_invariant_in_the_first_quarter_of_the_seeds() {
    run_part(0);
}

#[test]
fn removals_keep_every_invariant_in_the_second_quarter_of_the_seeds() {
    run_part(1);
}

#[test]
fn removals_keep_every_invariant_in_the_third_quarter_of_the_seeds() {
    run_part(2);
}

#[test]
fn removals_keep_every_invariant_in_the_fourth_quarter_of_the_seeds() {
    run_part(3);
}
