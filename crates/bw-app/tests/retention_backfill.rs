//! The history from before the upgrade starts to age at the first trusted
//! pass (FEATURES F-3.4) a batch per write, under any policy, and a stop
//! ends the pass between batches.

mod support;

use std::sync::Arc;

use bw_core::ports::{HistoryCut, StatePort};
use bw_core::retention::Retention;
use support::history::{Begin, DAY, EVERY, History, START};
use support::{Setup, within};

const ROWS: usize = 250;

async fn unaged(state: &dyn StatePort) -> u64 {
    state.count_history(HistoryCut::Unaged).await.expect("count")
}

#[tokio::test(start_paused = true)]
async fn the_first_trusted_pass_starts_old_history_ageing_a_batch_per_write() {
    let (history, gated) = History::gated(Retention::Forever).await;
    let ids = history.seed_unaged_many(ROWS, START - 2 * DAY).await;

    history.pass_after(EVERY).await;

    assert_eq!(gated.ageing_batches(), [0, 100, 100, 50], "100 a write");
    assert_eq!(unaged(history.fixture.state.as_ref()).await, 0);
    let job = history
        .fixture
        .state
        .job(ids[0])
        .await
        .expect("read")
        .expect("kept");
    assert_eq!(job.ages_from.map(|at| at.0), Some(START + 900));
}

#[tokio::test(start_paused = true)]
async fn a_stop_ends_the_ageing_between_batches_and_the_next_start_does_the_rest() {
    let (history, gated) = History::gated(Retention::Forever).await;
    history.seed_unaged_many(ROWS, START - 2 * DAY).await;
    gated.hold_next_ageing();
    history.clock.advance(EVERY);
    gated.read_held().await;

    let engine = history.fixture.engine.clone();
    let mut stop = tokio::spawn(async move { engine.stop().await });
    assert!(within(&mut stop).await.is_none(), "waits for the batch under way");
    gated.release();
    within(stop).await.expect("stops").expect("joins");

    assert_eq!(gated.ageing_batches(), [0, 100], "none after the stop");
    let state = Arc::clone(&history.fixture.state);
    assert_eq!(unaged(state.as_ref()).await, 150);
    let again = History::begin(Begin {
        setup: Setup {
            state: Arc::clone(&state),
            ..Setup::default()
        },
        started: history.now(),
        seen: None,
        ..Begin::new(Retention::Forever)
    })
    .await;
    assert_eq!(unaged(again.fixture.state.as_ref()).await, 0, "the rest at start");
}
