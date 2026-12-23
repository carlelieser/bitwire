//! A connection's failure, waiting for the next checkpoint, is logged
//! ahead of the change that follows it.

use std::sync::Arc;

use crate::support::splitting::{CHUNK, MIDWAY, add, reset, splitting_setup};
use crate::support::{BLOCK, Break, Fixture, GatedProtocol, URL};
use bw_core::ids::JobId;
use bw_core::job::{JobErrorKind, PauseReason, State};
use bw_core::log::LogEvent;
use bw_core::ports::{AdapterFailure, Retry};
use bw_testkit::fakes::MemoryState;

/// A job whose connection failed, with the failure not yet stored.
async fn failed_a_connection() -> (Fixture, JobId) {
    let state = Arc::new(MemoryState::default());
    let held = GatedProtocol::gated_at(4 * BLOCK - CHUNK);
    let (fixture, _) = Fixture::start_breaking(splitting_setup(state), held, reset()).await;
    let id = fixture.engine.add(add()).await.expect("add").id;
    let reopened = || fixture.protocol.opens().contains(&(MIDWAY..2 * BLOCK));
    fixture.until("the failed range reopened", reopened).await;
    (fixture, id)
}

/// Where the failure and `next` are in the job's log.
async fn positions(fixture: &Fixture, id: JobId, next: &LogEvent) -> (usize, usize) {
    let logged = fixture.logged(id).await;
    let is_failed = |event: &LogEvent| matches!(event, LogEvent::ConnectionFailed { .. });
    let failed = logged.iter().position(is_failed).expect("the failure is logged");
    let followed = logged
        .iter()
        .position(|event| event == next)
        .expect("the change is logged");
    (failed, followed)
}

#[tokio::test(start_paused = true)]
async fn a_failure_before_a_pause_is_logged_before_it() {
    let (fixture, id) = failed_a_connection().await;

    fixture.engine.pause(id).await.expect("pause");
    fixture.engine.resume(id).await.expect("resume");
    fixture.protocol.release();
    fixture.wait_for_state(id, State::Complete).await;

    let paused = LogEvent::Paused {
        reason: PauseReason::User,
    };
    let (failed, pause) = positions(&fixture, id, &paused).await;
    assert!(failed < pause, "{:?}", fixture.logged(id).await);
}

#[tokio::test(start_paused = true)]
async fn a_failure_before_a_quick_resume_is_logged_before_the_pause_and_resume() {
    let (fixture, id) = failed_a_connection().await;

    fixture.engine.pause(id).await.expect("pause");
    fixture.engine.resume(id).await.expect("resume");

    let (failed, resumed) = positions(&fixture, id, &LogEvent::Resumed).await;
    assert!(failed < resumed, "{:?}", fixture.logged(id).await);
}

#[tokio::test(start_paused = true)]
async fn a_failure_before_the_job_fails_is_logged_before_the_failure() {
    let state = Arc::new(MemoryState::default());
    let (fixture, breaking) =
        Fixture::start_breaking(splitting_setup(state), GatedProtocol::open(), reset()).await;
    let refused = AdapterFailure::new(JobErrorKind::HttpStatus, Retry::Fatal, "HTTP 403");
    let rule = Break {
        offset: 2 * BLOCK - CHUNK,
        times: 1,
        failure: refused,
    };
    breaking.break_streams_of(URL, rule);

    let id = fixture.engine.add(add()).await.expect("add").id;
    fixture
        .wait_for(id, |job| matches!(job.state, State::Failed(_)))
        .await;

    let logged = fixture.logged(id).await;
    let is_failed = |event: &LogEvent| matches!(event, LogEvent::ConnectionFailed { .. });
    let failed = logged
        .iter()
        .position(is_failed)
        .expect("the connection's failure");
    let is_fatal = |event: &LogEvent| matches!(event, LogEvent::Failed { .. });
    let fatal = logged.iter().position(is_fatal).expect("the job's failure");
    assert!(failed < fatal, "{logged:?}");
}

#[tokio::test(start_paused = true)]
async fn a_failure_before_the_download_ends_is_logged_before_the_end() {
    let (fixture, id) = failed_a_connection().await;

    fixture.protocol.release();
    fixture.wait_for_state(id, State::Complete).await;

    let (failed, completed) = positions(&fixture, id, &LogEvent::Completed).await;
    assert!(failed < completed, "{:?}", fixture.logged(id).await);
}
