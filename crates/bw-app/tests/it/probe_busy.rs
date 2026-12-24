//! FEATURES F-2.1 and ARCHITECTURE §9.2: `job.probe` waits for a place
//! under its host's and the global limits at most 5 seconds on the
//! engine's clock, and sends nothing while its host is quiet: it answers
//! which limit stayed full, or until when the host asked to wait.

use std::time::Duration;

use bw_app::AppError;
use bw_core::api::ConnectionLimit;
use bw_core::locator::Locator;
use bw_core::request::RequestContext;
use bw_core::time::Timestamp;
use tokio::time::Instant;

use crate::support::hosted::{Hosted, capped};
use crate::support::{idle, within};

const FIRST: &str = "https://example.com/first/file.bin";
const SECOND: &str = "https://example.com/second/file.bin";
const ELSEWHERE: &str = "https://example.org/other/file.bin";
const LATER: &str = "https://example.org/later/file.bin";
/// The wall time the test engine's clock starts at.
const START_WALL: i64 = 1_700_000_000;

async fn probe(hosted: &Hosted, url: &str) -> Result<bw_core::ports::Probe, AppError> {
    let input = Locator::parse(url).expect("test URL");
    let probing = hosted.engine.probe(input, RequestContext::default());
    within(probing).await.expect("the probe was answered")
}

#[tokio::test(start_paused = true)]
async fn a_probe_of_a_quiet_host_answers_busy_at_once_and_sends_nothing() {
    let hosted = Hosted::start(capped(4, 64)).await;
    hosted.add(FIRST).await;
    let first = hosted.held_of(FIRST).await;
    hosted.server.busy(first.id, Duration::from_secs(30));
    idle().await;

    let asked = Instant::now();
    let probed = probe(&hosted, SECOND).await;

    let retry_at = Timestamp(START_WALL + 30);
    assert_eq!(probed.err(), Some(AppError::HostBusy(retry_at)));
    assert_eq!(asked.elapsed(), Duration::ZERO);
    assert_eq!(hosted.server.arrived().len(), 1, "the probe was sent");
}

#[tokio::test(start_paused = true)]
async fn a_probe_names_the_host_limit_once_it_has_waited_five_seconds() {
    let hosted = Hosted::start(capped(1, 64)).await;
    hosted.add(FIRST).await;
    hosted.held_of(FIRST).await;

    let asked = Instant::now();
    let probed = probe(&hosted, SECOND).await;

    assert_eq!(
        probed.err(),
        Some(AppError::ConnectionsInUse(ConnectionLimit::Host))
    );
    assert_eq!(asked.elapsed(), Duration::from_secs(5));
    assert_eq!(hosted.server.arrived().len(), 1, "the probe was sent");
}

#[tokio::test(start_paused = true)]
async fn a_probe_names_the_global_limit_when_its_host_has_room() {
    let hosted = Hosted::start(capped(4, 1)).await;
    hosted.add(ELSEWHERE).await;
    hosted.held_of(ELSEWHERE).await;

    let probed = probe(&hosted, SECOND).await;

    assert_eq!(
        probed.err(),
        Some(AppError::ConnectionsInUse(ConnectionLimit::Global))
    );
    assert_eq!(hosted.server.arrived().len(), 1, "the probe was sent");
}

/// The place the quieting reply frees goes to a job ahead in line, so
/// only the quiet period can end the probe's wait (decision A-38).
#[tokio::test(start_paused = true)]
async fn a_host_quieted_while_a_probe_waits_ends_the_wait_with_busy() {
    let hosted = Hosted::start(capped(4, 2)).await;
    hosted.add(FIRST).await;
    let first = hosted.held_of(FIRST).await;
    hosted.add(ELSEWHERE).await;
    hosted.held_of(ELSEWHERE).await;
    hosted.add(LATER).await;
    hosted.settled().await;
    let engine = hosted.engine.clone();
    let input = Locator::parse(SECOND).expect("test URL");
    let asked = Instant::now();
    let probing = tokio::spawn(async move { engine.probe(input, RequestContext::default()).await });

    tokio::time::sleep(Duration::from_secs(2)).await;
    hosted.server.busy(first.id, Duration::from_secs(30));
    let probed = within(probing).await.expect("the probe was answered");

    let retry_at = Timestamp(START_WALL + 2 + 30);
    assert_eq!(
        probed.expect("the probe task").err(),
        Some(AppError::HostBusy(retry_at))
    );
    assert_eq!(asked.elapsed(), Duration::from_secs(2));
    hosted.held_of(LATER).await;
}
