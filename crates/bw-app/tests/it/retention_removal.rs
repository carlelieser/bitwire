//! A person's removal and the retention pass never both remove a job
//! (FEATURES F-3.4): whichever holds the jobs lock first removes it, and
//! the other finds it gone, and a pass leaves a job a removal has marked
//! to that removal. An Undo brings a finished job back as if it
//! had just completed, so the next pass does not take it out again.

const HOUR: Duration = Duration::from_secs(3_600);

use crate::support;

use std::time::Duration;

use bw_app::{AppError, Data};
use bw_core::ids::JobId;
use bw_core::ports::{DomainEvent, JobRecord, StatePort};
use bw_core::retention::Retention;
use bw_core::time::Timestamp;
use support::history::{Begin, History, PAUSE, START};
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

/// A removal marks the job, then reads it outside the jobs lock; a pass
/// that runs meanwhile leaves the marked job to the removal.
#[tokio::test(start_paused = true)]
async fn a_pass_leaves_a_job_a_removal_has_marked_to_that_removal() {
    let (history, gated) = History::gated(Retention::Forever).await;
    let old = history.complete(40).await;
    history.clock.advance(PAUSE);
    let at = history.clock.elapsed();

    gated.hold_next_read_of(old);
    let engine = history.fixture.engine.clone();
    let removal = tokio::spawn(async move { engine.remove(old, Data::KeepFinished).await });
    gated.read_held().await;
    history.patch("30d").await;
    history.finished_pass(at).await;
    gated.release();
    let removed = removal.await.expect("joins");

    assert!(matches!(removed, Ok(Some(_))), "the removal took it: {removed:?}");
    assert!(!history.is_listed(old).await);
    let events = history.fixture.events.events();
    let removals = events
        .iter()
        .filter(|event| **event == DomainEvent::JobRemoved { job: old });
    assert_eq!(removals.count(), 1, "removed once, by the removal");
}

/// Removes the job and brings it back by Undo; what came back.
async fn removed_and_back(history: &History, id: JobId) -> JobRecord {
    let engine = &history.fixture.engine;
    let removed = engine.remove(id, Data::KeepFinished).await.expect("remove");
    let undo = removed.expect("undo");
    let restored = engine.restore(undo).await.expect("restore");
    restored.jobs.into_iter().next().expect("back")
}

/// Once this run has held the clock and the clock keeps step, a job back
/// by Undo starts to age as it returns, as one that has just completed.
#[tokio::test(start_paused = true)]
async fn a_job_back_by_undo_while_held_in_step_ages_from_its_return() {
    let history = History::start(Retention::Forever, 100).await;
    history.passes_until(HOUR).await;
    let before = history.download().await;
    history.clock.advance(PAUSE);

    let back = removed_and_back(&history, before.id).await;

    assert!(back.completion > before.completion, "last in the order");
    assert_eq!(back.ages_from, Some(Timestamp(history.now())));
}

/// While a reading is watched, a job back by Undo is a new completion: it
/// waits past that watch's hold, for the next one.
#[tokio::test(start_paused = true)]
async fn a_job_back_by_undo_during_a_watch_waits_for_the_hold_after() {
    let history = History::begin(Begin {
        seen: None,
        ..Begin::new(Retention::Forever)
    })
    .await;
    let before = history.download().await;

    let back = removed_and_back(&history, before.id).await;

    assert!(back.completion > before.completion, "last in the order");
    assert_eq!(back.ages_from, None);
    history.passes_until(HOUR).await;
    let read = async || history.fixture.state.job(back.id).await.expect("read");
    assert_eq!(read().await.expect("listed").ages_from, None, "the watch held");
    history.passes_until(2 * HOUR).await;
    let ages_from = read().await.expect("listed").ages_from;
    assert_eq!(ages_from, Some(Timestamp(START + 7_200)), "the hold after");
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
    let undo = removed.expect("undo");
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
