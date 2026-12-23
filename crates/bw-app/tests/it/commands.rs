mod support;

use bw_app::{AddJob, AppError};
use bw_core::ids::JobId;
use bw_core::job::{JobErrorKind, State};
use bw_core::locator::Locator;
use bw_core::log::LogEvent;
use bw_core::ports::{AdapterFailure, Retry};
use support::{BLOCK, Fixture, GatedProtocol, URL, body, folder};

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

/// Where the first range opened after the first `earlier` opens starts.
/// Later opens may race the last bytes (ARCHITECTURE §7.2), so only the
/// first says where the attempt began.
fn first_open_after(fixture: &Fixture, earlier: usize) -> u64 {
    fixture.protocol.opens().get(earlier).expect("an open").start
}

fn has_the_whole_file(fixture: &Fixture) -> bool {
    fixture.storage.file(&folder().join("file.bin")).as_deref() == Some(&body()[..])
}

#[tokio::test(start_paused = true)]
async fn a_retry_goes_on_from_the_bytes_already_on_disk() {
    let (fixture, id) = failed_halfway().await;
    let earlier = fixture.protocol.opens().len();

    fixture.engine.retry(id, false).await.expect("retry");

    fixture.wait_for_state(id, State::Complete).await;
    assert_eq!(first_open_after(&fixture, earlier), 2 * BLOCK);
    assert!(has_the_whole_file(&fixture));
    let logged = fixture.logged(id).await;
    assert!(logged.contains(&LogEvent::Retried), "{logged:?}");
}

#[tokio::test(start_paused = true)]
async fn a_restart_fetches_every_byte_again() {
    let (fixture, id) = failed_halfway().await;
    let earlier = fixture.protocol.opens().len();

    let queued = fixture.engine.retry(id, true).await.expect("retry");
    assert_eq!(queued.completed_bytes, 0);

    fixture.wait_for_state(id, State::Complete).await;
    assert_eq!(first_open_after(&fixture, earlier), 0);
    assert!(has_the_whole_file(&fixture));
}

#[tokio::test(start_paused = true)]
async fn a_new_link_replaces_the_expired_one_and_keeps_progress() {
    let (fixture, id) = failed_halfway().await;
    let earlier = fixture.protocol.opens().len();
    let fresh = Locator::parse("https://mirror.example.com/files/file.bin").expect("URL");

    let queued = fixture
        .engine
        .refresh_source(id, fresh.clone())
        .await
        .expect("refresh");
    assert_eq!(queued.input, fresh);

    fixture.wait_for_state(id, State::Complete).await;
    assert_eq!(first_open_after(&fixture, earlier), 2 * BLOCK);
    let logged = fixture.logged(id).await;
    assert!(logged.contains(&LogEvent::LinkUpdated), "{logged:?}");
}

#[tokio::test(start_paused = true)]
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

#[tokio::test(start_paused = true)]
async fn a_forgotten_job_is_gone() {
    let (fixture, id) = failed_halfway().await;

    fixture.engine.forget(id).await.expect("forget");

    assert!(matches!(
        fixture.engine.job(id).await,
        Err(AppError::UnknownJob(_))
    ));
}
