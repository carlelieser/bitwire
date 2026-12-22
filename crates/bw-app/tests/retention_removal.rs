//! A person's removal and the retention pass never both remove a job
//! (FEATURES F-3.4): whichever holds the jobs lock first removes it, and
//! the other finds it gone. An Undo brings a finished job back as if it
//! had just completed, so the next pass does not take it out again.

mod support;

use std::sync::Arc;

use bw_app::{AppError, Data};
use bw_core::ports::DomainEvent;
use bw_core::retention::Retention;
use bw_testkit::fakes::MemoryState;
use support::gated_state::GatedState;
use support::history::{Begin, History, PAUSE};
use support::{Setup, idle};

#[tokio::test(start_paused = true)]
async fn a_removal_the_pass_got_to_first_finds_the_job_gone() {
    let state = Arc::new(MemoryState::default());
    let gated = Arc::new(GatedState::new(state.clone()));
    let history = History::begin(Begin {
        setup: Setup {
            state,
            ..Setup::default()
        },
        port: Some(gated.clone()),
        ..Begin::new(Retention::Forever)
    })
    .await;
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
