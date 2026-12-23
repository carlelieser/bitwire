//! A model of the engine's connection limits (FEATURES F-2.1, ARCHITECTURE
//! §7.2). Jobs on two hosts arrive, pause, resume, are removed, and see
//! their requests served, failed, delayed with `Retry-After`, or
//! redirected to the other host; sidecar lookups and `job.probe` calls
//! run beside them; the engine restarts, its limits change, and a global
//! speed limit comes and goes, in an order a seed picks. Whatever the
//! order, the server never sees a request past a limit or during a quiet
//! period it asked for, no job takes a connection on a host while one
//! there that wants one holds none, a paused or removed job sends nothing,
//! each `job.probe` waits its turn, every job completes, and every permit
//! comes back.

mod checks;
mod coverage;
mod finale;
mod model;
mod picks;
mod steps;

use std::ops::Range;
use std::time::Duration;

use self::coverage::Coverage;
use self::model::Model;
use self::steps::{Kind, WEIGHTS};

const STEPS: usize = 40;
/// The seeds every run tries; `BITWIRE_HOST_MODEL_SEEDS=2000..4000` tries
/// others instead, once.
const SEEDS: Range<u64> = 0..200;
/// How often each kind of step and check must have run over [`SEEDS`].
const AT_LEAST: usize = 10;
/// The most paused time a seed may take: a seed stuck waiting fails here.
const LONGEST: Duration = Duration::from_secs(600);

/// Runs one seed, adding what it covered to `coverage`.
async fn run(seed: u64, coverage: &mut Coverage) {
    let mut model = Model::start(seed).await;
    for _ in 0..STEPS {
        model.hosted.settled().await;
        let kind = model.picks.weighted(&WEIGHTS);
        model.coverage.at_a_limit += usize::from(model.is_at_a_limit());
        let before = model.snapshot().await;
        model.act(kind).await;
        model.hosted.settled().await;
        if kind != Kind::Restart {
            model.check_turns(&before).await;
        }
    }
    model.finish().await;
    coverage.absorb(&model.coverage);
}

fn seeds() -> Range<u64> {
    let Ok(range) = std::env::var("BITWIRE_HOST_MODEL_SEEDS") else {
        return SEEDS;
    };
    let (start, end) = range.split_once("..").expect("a range such as 2000..4000");
    start.parse().expect("a seed")..end.parse().expect("a seed")
}

/// Seeds a sweep of 2000..4000 failed on, each once the model wrongly took
/// a job for one that wanted a connection or a probe for one out of turn:
/// 2038, a job whose failed range waited out its backoff while another of
/// its ranges was served; 2409, the same with the speed limit on; 2784,
/// probes sent back to the end of the line as their host's limit fell.
const SWEPT: [u64; 3] = [2038, 2409, 2784];

#[tokio::test(start_paused = true)]
async fn the_seeds_a_sweep_failed_on_break_nothing() {
    let mut coverage = Coverage::default();
    for seed in SWEPT {
        run(seed, &mut coverage).await;
    }
}

#[tokio::test(start_paused = true)]
async fn no_order_of_steps_breaks_a_limit_a_quiet_period_or_a_turn() {
    let mut coverage = Coverage::default();
    let seeds = seeds();
    let is_every_run = seeds == SEEDS;
    for seed in seeds {
        let running = tokio::time::timeout(LONGEST, run(seed, &mut coverage));
        running
            .await
            .unwrap_or_else(|_| panic!("seed {seed} ran past {LONGEST:?}"));
    }
    eprintln!("{coverage:?}");
    if is_every_run {
        let counts = coverage.counts();
        assert!(counts.iter().all(|count| *count >= AT_LEAST), "{coverage:?}");
    }
}
