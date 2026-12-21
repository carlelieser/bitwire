//! A `Retry-After` reply holds back every job's new requests to that host,
//! probes included, until it is over (FEATURES F-2.3). Time is paused, so
//! it moves only when every task waits and a request a job may send is
//! sent before the clock passes it.

mod support;

use std::sync::Arc;
use std::time::Duration;

use bw_app::{AddJob, Data, Settings, Tuning};
use bw_core::ids::JobId;
use bw_core::job::{JobErrorKind, PauseReason, State};
use bw_core::locator::Locator;
use bw_core::ports::{AdapterFailure, ClockPort, JobRecord, Retry};
use support::{
    BLOCK, Break, Breaking, Fixture, GatedProtocol, PausedClock, Request, Setup, URL, folder, until,
};
use tokio::time::Instant;

const SAME_HOST: &str = "https://example.com/second/file.bin";
const OTHER_HOST: &str = "https://other.example/file.bin";
const CHUNK: u64 = 4 * 1024;
/// Streams that start before this wait here until the release.
const GATE: u64 = 3 * BLOCK;

/// Two connections over single-block ranges, never replaced or raced, and
/// sampled too rarely for a sample to open a connection in a test.
fn settings() -> Settings {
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
        ..support::settings()
    }
}

/// An engine whose streams break only where a test says.
async fn start() -> (Fixture, Arc<Breaking>) {
    start_on(GatedProtocol::gated_at(GATE)).await
}

async fn start_on(protocol: GatedProtocol) -> (Fixture, Arc<Breaking>) {
    let clock: Arc<dyn ClockPort> = Arc::new(PausedClock::default());
    let setup = Setup {
        settings: settings(),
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

fn busy_for(seconds: u64) -> AdapterFailure {
    let after = Retry::TransientAfter(Duration::from_secs(seconds));
    AdapterFailure::new(JobErrorKind::HttpStatus, after, "HTTP 503")
}

fn reset() -> AdapterFailure {
    AdapterFailure::new(JobErrorKind::Network, Retry::Transient, "reset")
}

fn at(offset: u64, failure: AdapterFailure) -> Break {
    Break {
        offset,
        times: 1,
        failure,
    }
}

/// Adds a job for `url`; a second job of the same name goes elsewhere.
async fn add(fixture: &Fixture, url: &str) -> JobId {
    let directory = (url != URL).then(|| folder().join("elsewhere"));
    let add = AddJob {
        input: Locator::parse(url).expect("fixture URL"),
        directory,
        queue: None,
    };
    fixture.engine.add(add).await.expect("add").id
}

/// When the `count`th failure was answered, once it was.
async fn failure(breaking: &Breaking, count: usize) -> Instant {
    until("the failure", || breaking.failed_at().len() >= count).await;
    breaking.failed_at()[count - 1]
}

fn requests_to(breaking: &Breaking, prefix: &str) -> Vec<Request> {
    let requests = breaking.requests().into_iter();
    requests
        .filter(|request| request.url.starts_with(prefix))
        .collect()
}

/// Requests to example.com after `start` and before `end`.
fn sent_between(breaking: &Breaking, start: Instant, end: Instant) -> Vec<Request> {
    let requests = requests_to(breaking, "https://example.com/").into_iter();
    requests
        .filter(|request| start < request.at && request.at < end)
        .collect()
}

async fn complete(fixture: &Fixture, ids: &[JobId]) {
    for &id in ids {
        fixture.wait_for_state(id, State::Complete).await;
    }
}

/// The running job's first stream stalls, so it keeps one connection open
/// throughout; its other one fails once the gate opens.
#[tokio::test(start_paused = true)]
async fn a_running_job_opens_nothing_on_the_host_until_another_jobs_retry_after_is_over() {
    let (fixture, breaking) = start_on(GatedProtocol::gated_at(GATE).stalling_first_at(0)).await;
    breaking.break_streams_of(URL, at(BLOCK, busy_for(30)));
    breaking.break_streams_of(SAME_HOST, at(GATE + CHUNK, reset()));
    add(&fixture, SAME_HOST).await;
    until("the running job opened its ranges", || {
        requests_to(&breaking, SAME_HOST).len() >= 3
    })
    .await;

    let busy = add(&fixture, URL).await;
    let replied = failure(&breaking, 1).await;
    fixture.protocol.release();
    let over = replied + Duration::from_secs(30);
    tokio::time::sleep_until(over).await;
    until("the running job reopened its range", || {
        let mut requests = requests_to(&breaking, SAME_HOST).into_iter();
        requests.any(|request| request.at >= over)
    })
    .await;
    fixture.wait_for_state(busy, State::Complete).await;

    let early = sent_between(&breaking, replied, over);
    assert!(early.is_empty(), "requests during the quiet period: {early:?}");
    let stalled = fixture.protocol.live(SAME_HOST);
    assert!(stalled >= 1, "the running connection stayed open");
}

#[tokio::test(start_paused = true)]
async fn a_job_added_to_the_quiet_host_waits_to_probe() {
    let (fixture, breaking) = start().await;
    breaking.break_streams_of(URL, at(BLOCK, busy_for(30)));
    let busy = add(&fixture, URL).await;
    let replied = failure(&breaking, 1).await;

    let added = add(&fixture, SAME_HOST).await;
    fixture.protocol.release();
    let over = replied + Duration::from_secs(30);
    tokio::time::sleep_until(over).await;
    complete(&fixture, &[busy, added]).await;

    let early = sent_between(&breaking, replied, over);
    assert!(early.is_empty(), "requests during the quiet period: {early:?}");
    let probes = requests_to(&breaking, SAME_HOST)
        .into_iter()
        .filter(|request| request.is_probe);
    assert!(probes.clone().count() > 0, "the added job probed");
    assert!(probes.into_iter().all(|probe| probe.at >= over));
}

#[tokio::test(start_paused = true)]
async fn a_retry_after_on_a_probe_quiets_the_host() {
    let (fixture, breaking) = start().await;
    breaking.fail_next_probe_of(URL, busy_for(30));
    fixture.protocol.release();
    let busy = add(&fixture, URL).await;
    let replied = failure(&breaking, 1).await;

    let added = add(&fixture, SAME_HOST).await;
    let over = replied + Duration::from_secs(30);
    tokio::time::sleep_until(over).await;
    complete(&fixture, &[busy, added]).await;

    let early = sent_between(&breaking, replied, over);
    assert!(early.is_empty(), "requests during the quiet period: {early:?}");
}

#[tokio::test(start_paused = true)]
async fn another_host_is_not_held_back() {
    let (fixture, breaking) = start().await;
    breaking.break_streams_of(URL, at(BLOCK, busy_for(30)));
    let busy = add(&fixture, URL).await;
    let replied = failure(&breaking, 1).await;

    let other = add(&fixture, OTHER_HOST).await;
    fixture.protocol.release();
    fixture.wait_for_state(other, State::Complete).await;

    let over = replied + Duration::from_secs(30);
    let requests = requests_to(&breaking, OTHER_HOST);
    assert!(requests.len() >= 2, "it probed and opened: {requests:?}");
    assert!(requests.iter().all(|request| request.at < over), "{requests:?}");
    complete(&fixture, &[busy]).await;
}

/// A second reply `later` seconds after the first, asking for `seconds`,
/// ends the quiet period at the later of the two ends.
async fn holds_until_the_later_end(later: u64, seconds: u64) {
    let (fixture, breaking) = start().await;
    breaking.break_streams_of(URL, at(BLOCK, busy_for(30)));
    breaking.break_streams_of(URL, at(GATE + CHUNK, busy_for(seconds)));
    let busy = add(&fixture, URL).await;
    let first = failure(&breaking, 1).await;
    tokio::time::sleep_until(first + Duration::from_secs(later)).await;
    fixture.protocol.release();
    let second = failure(&breaking, 2).await;

    let added = add(&fixture, SAME_HOST).await;
    let over = (first + Duration::from_secs(30)).max(second + Duration::from_secs(seconds));
    tokio::time::sleep_until(over).await;
    complete(&fixture, &[busy, added]).await;

    let early = sent_between(&breaking, first, over);
    assert!(early.is_empty(), "requests during the quiet period: {early:?}");
}

#[tokio::test(start_paused = true)]
async fn a_longer_retry_after_extends_the_quiet_period() {
    holds_until_the_later_end(10, 60).await;
}

#[tokio::test(start_paused = true)]
async fn a_shorter_retry_after_never_shortens_it() {
    holds_until_the_later_end(10, 5).await;
}

fn is_paused(job: &JobRecord) -> bool {
    matches!(
        job.state,
        State::Paused {
            reason: PauseReason::User,
            ..
        }
    )
}

/// How a job is stopped while it waits to probe.
#[derive(Clone, Copy, Debug)]
enum Ending {
    Pause,
    Removal,
}

#[tokio::test(start_paused = true)]
async fn a_job_waiting_out_the_quiet_period_stops_cleanly() {
    for ending in [Ending::Pause, Ending::Removal] {
        let (fixture, breaking) = start().await;
        breaking.break_streams_of(URL, at(BLOCK, busy_for(3600)));
        add(&fixture, URL).await;
        let replied = failure(&breaking, 1).await;
        let waiting = add(&fixture, SAME_HOST).await;
        fixture.wait_for_state(waiting, State::Starting).await;

        if let Ending::Pause = ending {
            fixture.engine.pause(waiting).await.expect("pause");
            fixture.wait_for(waiting, is_paused).await;
        }
        // Removal waits for the job's task to end, so it returns only once
        // the job stopped waiting.
        let engine = &fixture.engine;
        engine.remove(waiting, Data::KeepFinished).await.expect("remove");
        let quiet_end = replied + Duration::from_secs(3600);
        assert!(Instant::now() < quiet_end, "{ending:?}: the job stopped at once");
        assert!(engine.job(waiting).await.is_err(), "the job is gone");
        tokio::time::sleep_until(replied + Duration::from_secs(3601)).await;
        let sent = requests_to(&breaking, SAME_HOST);
        assert!(sent.is_empty(), "{ending:?}: {sent:?}");
    }
}
