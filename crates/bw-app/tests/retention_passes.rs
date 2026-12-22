//! How a retention pass runs beside the engine's life (FEATURES F-3.4,
//! ARCHITECTURE §2): it runs as the engine starts, skips a job it cannot
//! remove, and a stop waits for the job under way and ends the pass there.

mod support;

use bw_core::ports::{DomainEvent, StateWrite};
use bw_core::retention::Retention;
use support::history::{Begin, EVERY, History, PAUSE};
use support::{Setup, idle, within};

fn removals(history: &History) -> Vec<DomainEvent> {
    let events = history.fixture.events.events();
    let is_removal = |event: &&DomainEvent| matches!(event, DomainEvent::JobRemoved { .. });
    events.iter().filter(is_removal).cloned().collect()
}

#[tokio::test(start_paused = true)]
async fn a_due_pass_runs_as_the_engine_starts() {
    let first = History::start(Retention::Days(30), 100).await;
    let old = first.complete(40).await;
    first.fixture.engine.stop().await;

    let again = History::begin(Begin {
        setup: Setup {
            state: first.fixture.state.clone(),
            ..Setup::default()
        },
        seen: None,
        ..Begin::new(Retention::Days(30))
    })
    .await;

    assert!(!again.is_listed(old).await, "gone before the first timer");
}

#[tokio::test(start_paused = true)]
async fn a_stop_waits_for_the_job_under_way_and_ends_the_pass() {
    let (history, gated) = History::gated(Retention::Forever).await;
    let ids = [
        history.complete(42).await,
        history.complete(41).await,
        history.complete(40).await,
    ];
    gated.hold_next_job_read();
    history.patch("30d").await;
    gated.read_held().await;

    let engine = history.fixture.engine.clone();
    let mut stop = tokio::spawn(async move { engine.stop().await });
    assert!(within(&mut stop).await.is_none(), "waits for the job under way");
    gated.release();
    within(stop).await.expect("stops").expect("joins");

    assert!(!history.is_listed(ids[0]).await, "the job under way went whole");
    assert_eq!(removals(&history), [DomainEvent::JobRemoved { job: ids[0] }]);
    history.clock.advance(EVERY + PAUSE);
    idle().await;
    assert!(history.is_listed(ids[1]).await, "left for the next start");
    assert!(history.is_listed(ids[2]).await);
}

#[tokio::test(start_paused = true)]
async fn a_stop_waits_for_a_pass_under_way_which_then_removes_nothing() {
    let (history, gated) = History::gated(Retention::Forever).await;
    let old = history.complete(40).await;
    gated.hold_next_history_read();
    history.patch("30d").await;
    gated.read_held().await;

    let engine = history.fixture.engine.clone();
    let mut stop = tokio::spawn(async move { engine.stop().await });
    assert!(within(&mut stop).await.is_none(), "waits for the pass");
    gated.release();
    within(stop).await.expect("stops").expect("joins");

    assert!(history.is_listed(old).await, "left for the next start");
    assert_eq!(removals(&history), []);
}

#[tokio::test(start_paused = true)]
async fn a_job_that_cannot_be_removed_is_reported_skipped_and_tried_again() {
    let (history, gated) = History::gated(Retention::Forever).await;
    let ids = [
        history.complete(42).await,
        history.complete(41).await,
        history.complete(40).await,
    ];
    let stuck = ids[1];
    gated.refuse_batches_with(move |write| matches!(write, StateWrite::DeleteJob(id) if *id == stuck));
    history.clock.advance(PAUSE);
    let at = history.clock.elapsed();

    history.patch("30d").await;
    history.finished_pass(at).await;

    assert!(!history.is_listed(ids[0]).await);
    assert!(history.is_listed(stuck).await);
    assert!(!history.is_listed(ids[2]).await, "the rest still went");
    let warnings = history.warnings();
    assert!(
        warnings
            .iter()
            .any(|warning| warning.contains(&stuck.to_string())),
        "{warnings:?}"
    );

    gated.refuse_batches_with(|_| false);
    history.pass_after(EVERY).await;

    assert!(!history.is_listed(stuck).await, "the next pass took it");
}
