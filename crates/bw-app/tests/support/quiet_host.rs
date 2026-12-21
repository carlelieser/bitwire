//! The engine and helpers the host quiet period tests share: paused time,
//! two connections per job, and streams that break only where a test says.

use std::sync::Arc;
use std::time::Duration;

use bw_app::{AddJob, Settings, Tuning};
use bw_core::ids::JobId;
use bw_core::job::{JobErrorKind, State};
use bw_core::locator::Locator;
use bw_core::ports::{AdapterFailure, Retry};
use tokio::time::Instant;

use super::{BLOCK, Break, Breaking, Fixture, GatedProtocol, PausedClock, Request, Setup, URL, folder};

pub const SAME_HOST: &str = "https://example.com/second/file.bin";
pub const OTHER_HOST: &str = "https://other.example/file.bin";
pub const CHUNK: u64 = 4 * 1024;
/// Streams that start before this wait here until the release.
pub const GATE: u64 = 3 * BLOCK;

/// Two connections over single-block ranges, never replaced or raced, and
/// sampled too rarely for a sample to open a connection in a test.
pub fn settings() -> Settings {
    Settings {
        connections_per_job: 2,
        min_segment: BLOCK,
        checkpoint_interval: Duration::from_secs(1),
        tuning: Tuning {
            sample_every: Duration::from_secs(24 * 60 * 60),
            slow_for: Duration::MAX,
            endgame_permille: 0,
            ..Tuning::default()
        },
        ..super::settings()
    }
}

/// An engine whose streams break only where a test says.
pub async fn start() -> (Fixture, Arc<Breaking>) {
    start_on(GatedProtocol::gated_at(GATE)).await
}

pub async fn start_on(protocol: GatedProtocol) -> (Fixture, Arc<Breaking>) {
    start_with_clock(protocol, Arc::new(PausedClock::default())).await
}

pub async fn start_with_clock(protocol: GatedProtocol, clock: Arc<PausedClock>) -> (Fixture, Arc<Breaking>) {
    start_with(settings(), protocol, clock).await
}

pub async fn start_with(
    settings: Settings,
    protocol: GatedProtocol,
    clock: Arc<PausedClock>,
) -> (Fixture, Arc<Breaking>) {
    let setup = Setup {
        settings,
        clock,
        ..Setup::default()
    };
    let never = Break {
        offset: 0,
        times: 0,
        failure: reset(),
    };
    Fixture::start_breaking(setup, protocol, never).await
}

pub fn busy_for(seconds: u64) -> AdapterFailure {
    let after = Retry::TransientAfter(Duration::from_secs(seconds));
    AdapterFailure::new(JobErrorKind::HttpStatus, after, "HTTP 503")
}

pub fn reset() -> AdapterFailure {
    AdapterFailure::new(JobErrorKind::Network, Retry::Transient, "reset")
}

pub fn at(offset: u64, failure: AdapterFailure) -> Break {
    Break {
        offset,
        times: 1,
        failure,
    }
}

/// Adds a job for `url`; a second job of the same name goes elsewhere.
pub async fn add(fixture: &Fixture, url: &str) -> JobId {
    let directory = (url != URL).then(|| folder().join("elsewhere"));
    let add = AddJob {
        input: Locator::parse(url).expect("fixture URL"),
        directory,
        queue: None,
    };
    fixture.engine.add(add).await.expect("add").id
}

/// When the `count`th failure was answered, once it was.
pub async fn failure(fixture: &Fixture, breaking: &Breaking, count: usize) -> Instant {
    let has_failed = || breaking.failed_at().len() >= count;
    fixture.until("the failure", has_failed).await;
    breaking.failed_at()[count - 1]
}

pub fn requests_to(breaking: &Breaking, prefix: &str) -> Vec<Request> {
    let requests = breaking.requests().into_iter();
    requests
        .filter(|request| request.url.starts_with(prefix))
        .collect()
}

/// Requests to example.com after `start` and before `end`.
pub fn sent_between(breaking: &Breaking, start: Instant, end: Instant) -> Vec<Request> {
    let requests = requests_to(breaking, "https://example.com/").into_iter();
    requests
        .filter(|request| start < request.at && request.at < end)
        .collect()
}

pub async fn complete(fixture: &Fixture, ids: &[JobId]) {
    for &id in ids {
        fixture.wait_for_state(id, State::Complete).await;
    }
}
