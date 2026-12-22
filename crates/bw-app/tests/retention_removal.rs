//! A person's removal and the retention pass never both remove a job
//! (FEATURES F-3.4): whichever holds the jobs lock first removes it, and
//! the other finds it gone. An Undo brings a finished job back as if it
//! had just completed, so the next pass does not take it out again.

mod support;

use bw_app::{AppError, Data};
use bw_core::ports::DomainEvent;
use bw_core::retention::Retention;
use support::history::{History, PAUSE};
use support::idle;

#[tokio::test(start_paused = true)]
async fn a_removal_the_pass_got_to_first_finds_the_job_gone() {
    let (history, gated) = History::gated(Retention::Forever).await;
    let old = history.complete(40).await;

    // The pass reads the job under the jobs lock, and waits there.
    gated.hold_next_job_read();
    history.patch("30d").await;
    gated.read_held().await;
    let engine = history.fixture.engine.clone();
    let removal = tokio::spawn(async move { engine.remove(old, Data::KeepFinished).await });
    idle().await;
    gated.release();
    let removed = removal.await.expect("joins");

    assert!(
        matches!(removed, Err(AppError::UnknownJob(id)) if id == old),
        "{removed:?}"
    );
    let events = history.fixture.events.events();
    let removals = events
        .iter()
        .filter(|event| **event == DomainEvent::JobRemoved { job: old });
    assert_eq!(removals.count(), 1, "removed once, by the pass");
}

#[tokio::test(start_paused = true)]
async fn an_undone_removal_starts_the_job_ageing_again() {
    let history = History::start(Retention::Forever, 100).await;
    let old = history.complete(40).await;
    let engine = &history.fixture.engine;
    let removed = engine.remove(old, Data::KeepFinished).await.expect("remove");
    let undo = engine.keep_for_undo(removed.into_iter().collect()).expect("undo");
    engine.restore(undo).await.expect("restore");
    history.clock.advance(PAUSE);
    let at = history.clock.elapsed();

    history.patch("30d").await;
    history.finished_pass(at).await;

    assert!(history.is_listed(old).await, "aged from its return");
}

/// The pass listed both older jobs; the person then removes the two
/// newest and brings one back by Undo, in the same second it completed.
#[tokio::test(start_paused = true)]
async fn a_job_back_by_undo_while_the_pass_runs_is_not_the_one_it_listed() {
    let (history, gated) = History::gated(Retention::Forever).await;
    let oldest = history.download().await;
    let back = history.download().await;
    let newest = history.download().await;
    let at = history.clock.elapsed();
    gated.hold_next_history_read();
    history.patch("1 item").await;
    gated.read_held().await;

    let engine = &history.fixture.engine;
    engine
        .remove(newest.id, Data::KeepFinished)
        .await
        .expect("remove");
    let removed = engine.remove(back.id, Data::KeepFinished).await.expect("remove");
    let undo = engine.keep_for_undo(removed.into_iter().collect()).expect("undo");
    engine.restore(undo).await.expect("restore");
    gated.release();
    history.finished_pass(at).await;

    assert!(!history.is_listed(oldest.id).await, "listed, and still that job");
    assert!(history.is_listed(back.id).await, "back as a new completion");
}

#[tokio::test(start_paused = true)]
async fn the_place_of_a_removed_newest_job_is_never_handed_out_again() {
    let history = History::start(Retention::Forever, 100).await;
    history.download().await;
    let newest = history.download().await;
    let engine = &history.fixture.engine;
    engine
        .remove(newest.id, Data::KeepFinished)
        .await
        .expect("remove");

    let next = history.download().await;

    assert!(
        next.completion > newest.completion,
        "{:?} after {:?}",
        next.completion,
        newest.completion
    );
}
