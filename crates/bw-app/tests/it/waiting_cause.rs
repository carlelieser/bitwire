//! A job waiting for a retry keeps the failure that caused the wait, with
//! the wait, until the retried attempt's outcome replaces or clears it
//! (#680). Time is paused, so a wait passes once every task waits.

use std::sync::Arc;

use crate::support::GatedProtocol;
use crate::support::retry_cause::{
    add, after_waits, busy, cause, last_error, not_set_cause, not_set_view, proxy_not_set, start, told,
};
use bw_app::AppError;
use bw_core::job::{JobErrorKind, State};
use bw_core::ports::{AdapterFailure, Retry};

#[tokio::test(start_paused = true)]
async fn a_failure_that_schedules_a_retry_is_kept_with_the_wait_and_told_with_it() {
    let protocol = GatedProtocol::open();
    protocol.fail_next_probe(proxy_not_set());
    let fixture = start(&Arc::default(), protocol).await;
    let id = add(&fixture).await;

    let waiting = after_waits(&fixture, id, 1).await;

    assert!(waiting.retry_at.is_some(), "{waiting:?}");
    assert_eq!(cause(&waiting), not_set_cause());
    assert_eq!(last_error(&waiting), Some(not_set_view()));
    let changes = told(&fixture, id);
    let waits: Vec<_> = changes
        .iter()
        .filter(|(state, _)| *state == State::Waiting)
        .collect();
    assert_eq!(waits, [&(State::Waiting, Some(not_set_view()))], "{changes:?}");
    let others = changes.iter().filter(|(state, _)| *state != State::Waiting);
    assert!(others.clone().all(|(_, told)| told.is_none()), "{changes:?}");
}

#[tokio::test(start_paused = true)]
async fn the_cause_is_kept_through_the_retried_attempt_and_cleared_when_it_completes() {
    let protocol = GatedProtocol::held();
    protocol.fail_next_probe(proxy_not_set());
    let fixture = start(&Arc::default(), protocol).await;
    let id = add(&fixture).await;
    after_waits(&fixture, id, 1).await;

    let running = fixture.wait_for_state(id, State::Active).await;
    fixture.protocol.release();
    let complete = fixture.wait_for_state(id, State::Complete).await;

    assert_eq!(cause(&running), not_set_cause());
    assert_eq!(last_error(&running), None, "only a wait shows it");
    assert_eq!(cause(&complete), (None, None, None));
}

#[tokio::test(start_paused = true)]
async fn a_retry_that_fails_for_good_replaces_the_cause_with_the_jobs_failure() {
    let protocol = GatedProtocol::open();
    protocol.fail_next_probe(proxy_not_set());
    protocol.fail_next_probe(AdapterFailure::new(
        JobErrorKind::LinkExpired,
        Retry::Fatal,
        "403",
    ));
    let fixture = start(&Arc::default(), protocol).await;
    let id = add(&fixture).await;
    let waiting = after_waits(&fixture, id, 1).await;

    let failed = fixture.wait_for(id, |job| job.state.is_terminal()).await;

    assert_eq!(cause(&waiting), not_set_cause());
    let is_expired =
        matches!(failed.state, State::Failed(failure) if failure.kind == JobErrorKind::LinkExpired);
    assert!(is_expired, "{failed:?}");
    assert_eq!(cause(&failed), (None, None, Some("403".to_owned())));
    assert_eq!(last_error(&failed), None);
}

#[tokio::test(start_paused = true)]
async fn a_retry_that_fails_and_waits_again_replaces_the_cause_with_the_new_one() {
    let protocol = GatedProtocol::open();
    protocol.fail_next_probe(proxy_not_set());
    protocol.fail_next_probe(busy());
    let fixture = start(&Arc::default(), protocol).await;
    let id = add(&fixture).await;
    let first = after_waits(&fixture, id, 1).await;

    let second = after_waits(&fixture, id, 2).await;

    assert_eq!(cause(&first), not_set_cause());
    let replaced = (Some(JobErrorKind::HttpStatus), None, Some("HTTP 503".to_owned()));
    assert_eq!(cause(&second), replaced);
    let shown = last_error(&second).expect("the new cause shows");
    assert_eq!((shown.kind.as_str(), shown.detail), ("http_status", None));
}

#[tokio::test(start_paused = true)]
async fn pausing_a_waiting_job_clears_its_cause() {
    let protocol = GatedProtocol::open();
    protocol.fail_next_probe(proxy_not_set());
    let fixture = start(&Arc::default(), protocol).await;
    let id = add(&fixture).await;
    let waiting = after_waits(&fixture, id, 1).await;

    let paused = fixture.engine.pause(id).await.expect("pause");

    assert_eq!(cause(&waiting), not_set_cause());
    assert_eq!(cause(&paused), (None, None, None));
    let stored = fixture.engine.job(id).await.expect("job");
    assert_eq!(cause(&stored), (None, None, None));
    let changes = told(&fixture, id);
    let paused_told = changes
        .iter()
        .find(|(state, _)| matches!(state, State::Paused { .. }));
    assert!(matches!(paused_told, Some((_, None))), "{changes:?}");
}

#[tokio::test(start_paused = true)]
async fn a_refused_retry_of_a_waiting_job_keeps_its_cause() {
    let protocol = GatedProtocol::open();
    protocol.fail_next_probe(proxy_not_set());
    let fixture = start(&Arc::default(), protocol).await;
    let id = add(&fixture).await;
    after_waits(&fixture, id, 1).await;

    let refused = fixture.engine.retry(id, false).await;

    assert!(matches!(refused, Err(AppError::NotAllowed { .. })), "{refused:?}");
    let job = fixture.engine.job(id).await.expect("job");
    assert_eq!(job.state, State::Waiting);
    assert_eq!(cause(&job), not_set_cause());
    assert_eq!(last_error(&job), Some(not_set_view()));
}
