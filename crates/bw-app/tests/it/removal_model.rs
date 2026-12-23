//! A model-based test of removal, Undo, and the runs beside them
//! (ARCHITECTURE §9.2): seeded sequences of steps over a small world, each
//! checked after every step against an oracle that learns only from the
//! fakes' own record of what happened: the store's transactions, the
//! disk's operations, the events, and when each call began and answered.
//! Each sequence runs on a runtime of its own with time paused and the
//! engine on a manual clock, so a seed replays the same sequence:
//! `REMOVAL_MODEL_SEED=n` runs seed `n` alone and, should it fail, prints
//! everything the fakes recorded.

mod calls;
mod coverage;
mod describe;
mod det;
mod disk;
mod drain;
mod draws;
mod fence;
mod invariants;
mod learn;
mod ledger;
mod mirror;
mod model;
mod on_disk;
mod on_others;
mod on_pause;
mod on_removed;
mod on_restored;
mod on_tx;
mod oracle;
mod protocol;
mod rng;
mod spec;
mod steps;
mod store;
mod store_port;
mod taken;
mod truth;
mod undos;
mod world;

use std::io::Write;
use std::panic::AssertUnwindSafe;
use std::sync::{Arc, Mutex};

/// Sequences per test; the tests run seeds `0..4 * SEQUENCES` between them.
const SEQUENCES: u64 = 75;
/// Names the one seed to replay.
pub const REPLAY: &str = "REMOVAL_MODEL_SEED";

/// One sequence on a runtime of its own: what it covered, or its failure
/// with the seed.
fn sequence(seed: u64) -> Result<coverage::Coverage, String> {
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
/// is listed with its seed, then each with its steps. The seeds together
/// reach every case the model means to cover.
fn run_part(part: u64) {
    let mut seeds = part * SEQUENCES..(part + 1) * SEQUENCES;
    let replay = std::env::var(REPLAY)
        .ok()
        .map(|only| only.parse::<u64>().expect("a seed"));
    if let Some(only) = replay {
        seeds = if seeds.contains(&only) {
            only..only + 1
        } else {
            0..0
        };
    }
    let mut covered = coverage::Coverage::default();
    let mut failures = Vec::new();
    for seed in seeds {
        match sequence(seed) {
            Ok(reached) => covered.add(&reached),
            Err(failure) => failures.push(failure),
        }
    }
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
    if replay.is_some() {
        return;
    }
    let missing = covered.missing();
    assert!(
        missing.is_empty(),
        "never reached: {missing:?}; reached {}",
        covered.counts()
    );
    drop(writeln!(std::io::stderr().lock(), "reached {}", covered.counts()));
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
