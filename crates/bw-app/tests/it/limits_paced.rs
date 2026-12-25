//! F-2.4: a paced download behaves as an unpaced one does in all but its
//! speed, and what it learns under a limit says nothing about the host.

use crate::support::flowing::Flowing;
use crate::support::limited::{Limited, assert_rate, settings};
use bw_core::job::{JobErrorKind, State};
use bw_core::ports::{AdapterFailure, Retry, StatePort};
use tokio::time::Instant;

const A: &str = "https://example.com/a.bin";
const HOST: &str = "https://example.com:443";
const BLOCK: u64 = 64 * 1024;

#[tokio::test(start_paused = true)]
async fn a_download_holds_a_limit_of_10_mb_per_second() {
    const LIMIT: u64 = 10_000_000;
    let length = 32 * 1024 * 1024;
    let fixture = Limited::start(Flowing::default().serving(A, length), settings(4)).await;
    fixture
        .engine
        .set_download_limit(Some(LIMIT))
        .await
        .expect("limit");

    let start = Instant::now();
    let id = fixture.add(A, None).await;
    let done = fixture.completed(id, A).await;

    assert_rate(length, done - start, LIMIT);
}

#[tokio::test(start_paused = true)]
async fn a_failure_the_server_answers_mid_range_reaches_the_job_under_a_limit() {
    let failure = AdapterFailure::new(JobErrorKind::HttpStatus, Retry::Fatal, "the range was refused");
    let protocol = Flowing::default()
        .serving(A, 4 * BLOCK)
        .failing_after(BLOCK, failure);
    let fixture = Limited::start(protocol, settings(1)).await;
    fixture
        .engine
        .set_download_limit(Some(64_000))
        .await
        .expect("limit");

    let id = fixture.add(A, None).await;
    let failed = fixture.until(id, |job| job.state.is_terminal()).await;

    let State::Failed(failure) = failed.state else {
        panic!("the job failed: {:?}", failed.state);
    };
    assert_eq!(failure.kind, JobErrorKind::HttpStatus);
    assert_eq!(
        failed.failure_message().map(|message| message.as_str()),
        Some("the range was refused")
    );
}

#[tokio::test(start_paused = true)]
async fn a_download_paced_by_a_limit_teaches_the_host_nothing() {
    let fixture = Limited::start(Flowing::default().serving(A, 4 * BLOCK), settings(4)).await;
    fixture
        .engine
        .set_download_limit(Some(64_000))
        .await
        .expect("limit");

    let id = fixture.add(A, None).await;
    fixture.completed(id, A).await;

    let learned = fixture.state.host_profile(HOST).await.expect("read");
    assert_eq!(learned, None);
}

#[tokio::test(start_paused = true)]
async fn an_unlimited_download_teaches_the_host_its_count() {
    let fixture = Limited::start(Flowing::default().serving(A, 4 * BLOCK), settings(4)).await;

    let id = fixture.add(A, None).await;
    fixture.completed(id, A).await;

    let learned = fixture.state.host_profile(HOST).await.expect("read");
    assert!(learned.is_some(), "the count is learned without a limit");
}
