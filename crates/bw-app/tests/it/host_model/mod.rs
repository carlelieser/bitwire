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
const SEEDS: Range<u64> = 0..200;
/// Run with `--run-ignored only`.
const SWEPT_SEEDS: Range<u64> = 2000..4000;
const AT_LEAST: usize = 10;
/// A seed stuck waiting fails here.
const LONGEST: Duration = Duration::from_secs(600);

type Arrived = Vec<(String, bool, Duration)>;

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

/// A seed decides its run, so the second run must replay the first exactly.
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

/// A runtime of its own, so no task left from an earlier seed's engine takes
/// turns in its run.
fn run_alone(seed: u64, coverage: &mut Coverage) -> Arrived {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .start_paused(true)
        .build()
        .expect("a runtime");
    let running = runtime.block_on(async { tokio::time::timeout(LONGEST, run(seed, coverage)).await });
    running.unwrap_or_else(|_| panic!("seed {seed} ran past {LONGEST:?}"))
}

/// Seeds from the 2000..4000 sweep that each catch a model error: 2038, a
/// failed range waiting out its backoff while another is served; 2409, the
/// same under the speed limit; 2784, probes sent to the back of the line as
/// their host's limit falls.
const SWEPT: [u64; 3] = [2038, 2409, 2784];

#[test]
fn the_seeds_a_sweep_failed_on_break_nothing() {
    replay_all(SWEPT, &mut Coverage::default());
}

#[test]
fn no_order_of_steps_breaks_a_limit_a_quiet_period_or_a_turn() {
    let mut coverage = Coverage::default();
    replay_all(SEEDS, &mut coverage);
    let counts = coverage.counts();
    assert!(counts.iter().all(|count| *count >= AT_LEAST), "{coverage:?}");
}

#[test]
#[ignore = "a sweep of 2,000 seeds, run on demand"]
fn a_sweep_of_other_seeds_breaks_nothing() {
    let mut coverage = Coverage::default();
    for seed in SWEPT_SEEDS {
        run_alone(seed, &mut coverage);
    }
}
