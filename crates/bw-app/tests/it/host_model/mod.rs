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
/// The seeds every run tries.
const SEEDS: Range<u64> = 0..200;
/// The seeds a sweep tries, on demand: `--run-ignored only`.
const SWEPT_SEEDS: Range<u64> = 2000..4000;
/// How often each kind of step and check must have run over [`SEEDS`].
const AT_LEAST: usize = 10;
/// The most paused time a seed may take: a seed stuck waiting fails here.
const LONGEST: Duration = Duration::from_secs(600);

/// Every request the server saw in a run: its link, whether a probe, and
/// when after the start.
type Arrived = Vec<(String, bool, Duration)>;

/// Runs one seed, adding what it covered to `coverage`; returns what the
/// server saw.
async fn run(seed: u64, coverage: &mut Coverage) -> Arrived {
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
    model.arrived()
}

/// Runs each of `seeds` twice, adding what the first run covered to
/// `coverage`, and expects the second to replay the first: a seed decides
/// its run, so the server sees the same requests in the same order at the
/// same times, and a seed that failed fails again.
fn replay_all(seeds: impl IntoIterator<Item = u64>, coverage: &mut Coverage) {
    for seed in seeds {
        let first = run_alone(seed, coverage);
        let again = run_alone(seed, &mut Coverage::default());
        assert!(
            first == again,
            "seed {seed} did not replay: {first:?}, then {again:?}"
        );
    }
}

/// Runs `seed` on a runtime of its own, with time paused, so no task left
/// from an earlier seed's engine takes turns in its run, within
/// [`LONGEST`]; returns what [`run`] returns.
fn run_alone(seed: u64, coverage: &mut Coverage) -> Arrived {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .start_paused(true)
        .build()
        .expect("a runtime");
    let running = runtime.block_on(async { tokio::time::timeout(LONGEST, run(seed, coverage)).await });
    running.unwrap_or_else(|_| panic!("seed {seed} ran past {LONGEST:?}"))
}

/// Seeds a sweep of 2000..4000 failed on, each once the model wrongly took
/// a job for one that wanted a connection or a probe for one out of turn:
/// 2038, a job whose failed range waited out its backoff while another of
/// its ranges was served; 2409, the same with the speed limit on; 2784,
/// probes sent back to the end of the line as their host's limit fell.
const SWEPT: [u64; 3] = [2038, 2409, 2784];

#[test]
fn the_seeds_a_sweep_failed_on_break_nothing() {
    replay_all(SWEPT, &mut Coverage::default());
}

/// Each seed runs twice: a run that an order the test does not control
/// could change fails here (see [`replay_all`]).
#[test]
fn no_order_of_steps_breaks_a_limit_a_quiet_period_or_a_turn() {
    let mut coverage = Coverage::default();
    replay_all(SEEDS, &mut coverage);
    let counts = coverage.counts();
    assert!(counts.iter().all(|count| *count >= AT_LEAST), "{coverage:?}");
}

/// The sweep that found [`SWEPT`], run on demand.
#[test]
#[ignore = "a sweep of 2,000 seeds, run on demand"]
fn a_sweep_of_other_seeds_breaks_nothing() {
    let mut coverage = Coverage::default();
    for seed in SWEPT_SEEDS {
        run_alone(seed, &mut coverage);
    }
}
