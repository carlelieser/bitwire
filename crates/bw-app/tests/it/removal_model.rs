//! `REMOVAL_MODEL_SEED=n` replays seed `n` alone and, should it fail,
//! prints everything the fakes recorded.

mod beside;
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
mod owed;
mod protocol;
mod removing;
mod rng;
mod scenes;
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

/// Run one after another: ids come from a clock that only moves forward
/// across the process, so parallel sequences would draw them in a varying
/// order.
const SEQUENCES: u64 = 600;
pub const REPLAY: &str = "REMOVAL_MODEL_SEED";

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

#[test]
fn removals_keep_every_invariant_and_together_reach_every_case() {
    let replay = std::env::var(REPLAY)
        .ok()
        .map(|only| only.parse::<u64>().expect("a seed"));
    let seeds = replay.map_or(0..SEQUENCES, |only| only..only + 1);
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
    println!("reached {}", covered.counts());
    let missing = covered.missing();
    assert!(
        missing.is_empty(),
        "never reached: {missing:?}; reached {}",
        covered.counts()
    );
    drop(writeln!(std::io::stderr().lock(), "reached {}", covered.counts()));
}
