mod support;

use bw_app::{AddJob, AppError};
use bw_core::ids::JobId;
use bw_core::job::{JobErrorKind, State};
use bw_core::locator::Locator;
use bw_core::ports::{AdapterFailure, Retry};
use support::{BLOCK, Fixture, GatedProtocol, URL};

fn expired() -> AdapterFailure {
    AdapterFailure::new(JobErrorKind::LinkExpired, Retry::Fatal, "403")
}

/// A job that wrote two blocks, then failed when it tried to go on.
async fn failed_halfway() -> (Fixture, JobId) {
    let fixture = Fixture::start(GatedProtocol::gated_at(2 * BLOCK)).await;
    let add = AddJob {
        input: Locator::parse(URL).expect("URL"),
        directory: None,
        queue: None,
    };
    let job = fixture.engine.add(add).await.expect("add");
    fixture
        .wait_for(job.id, |job| job.completed_bytes >= 2 * BLOCK)
        .await;
    fixture.engine.pause(job.id).await.expect("pause");
    fixture.protocol.fail_next_open(expired());
    fixture.engine.resume(job.id).await.expect("resume");
    fixture
        .wait_for(job.id, |job| matches!(job.state, State::Failed(_)))
        .await;
    fixture.protocol.release();
    (fixture, job.id)
}

fn last_open_start(fixture: &Fixture) -> u64 {
    fixture.protocol.opens().last().expect("an open").start
}

#[tokio::test]
async fn a_retry_goes_on_from_the_bytes_already_on_disk() {
    let (fixture, id) = failed_halfway().await;

    fixture.engine.retry(id, false).await.expect("retry");

    fixture.wait_for_state(id, State::Complete).await;
    assert_eq!(last_open_start(&fixture), 2 * BLOCK);
}

#[tokio::test]
async fn a_restart_fetches_every_byte_again() {
    let (fixture, id) = failed_halfway().await;

    let queued = fixture.engine.retry(id, true).await.expect("retry");
    assert_eq!(queued.completed_bytes, 0);

    fixture.wait_for_state(id, State::Complete).await;
    assert_eq!(last_open_start(&fixture), 0);
}

#[tokio::test]
async fn a_new_link_replaces_the_expired_one_and_keeps_progress() {
    let (fixture, id) = failed_halfway().await;
    let fresh = Locator::parse("https://mirror.example.com/files/file.bin").expect("URL");

    let queued = fixture
        .engine
        .refresh_source(id, fresh.clone())
        .await
        .expect("refresh");
    assert_eq!(queued.input, fresh);

    fixture.wait_for_state(id, State::Complete).await;
    assert_eq!(last_open_start(&fixture), 2 * BLOCK);
}

#[tokio::test]
async fn only_failed_jobs_are_retried() {
    let (fixture, id) = failed_halfway().await;
    fixture.engine.retry(id, false).await.expect("retry");
    fixture.wait_for_state(id, State::Complete).await;

    let refused = fixture.engine.retry(id, false).await;
    assert!(matches!(refused, Err(AppError::NotAllowed { .. })), "{refused:?}");
    let fresh = Locator::parse("https://mirror.example.com/file.bin").expect("URL");
    let refused = fixture.engine.refresh_source(id, fresh).await;
    assert!(matches!(refused, Err(AppError::NotAllowed { .. })), "{refused:?}");
}

#[tokio::test]
async fn a_forgotten_job_is_gone() {
    let (fixture, id) = failed_halfway().await;

    fixture.engine.forget(id).await.expect("forget");

    assert!(matches!(
        fixture.engine.job(id).await,
        Err(AppError::UnknownJob(_))
    ));
}
