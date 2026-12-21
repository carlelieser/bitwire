mod support;

use std::ops::Range;
use std::sync::Arc;
use std::time::{Duration, Instant};

use bw_app::{AddJob, Data, Settings, Tuning};
use bw_core::ids::JobId;
use bw_core::job::{JobErrorKind, PauseReason, State};
use bw_core::locator::Locator;
use bw_core::path::TargetPath;
use bw_core::ports::{AdapterFailure, ClockPort, DomainEvent, JobRecord, Preallocate, Retry, StoragePort};
use bw_core::time::Timestamp;
use bw_testkit::fakes::FakeClock;
use support::{BLOCK, Break, Fixture, GatedProtocol, PausedClock, Setup, URL, body, folder, until};

/// The gated protocol's chunk size.
const CHUNK: u64 = 4 * 1024;
/// Halfway through the second block.
const MIDWAY: u64 = BLOCK + BLOCK / 2;
const MINUTE: Duration = Duration::from_secs(60);
/// Another host, which a `Retry-After` from the first does not hold back.
const SECOND: &str = "https://example.org/second/file.bin";

/// Up to `connections` connections over single-block ranges, never
/// replaced or raced, so every open is one the test expects.
fn splitting(connections: usize) -> Settings {
    Settings {
        connections_per_job: connections,
        min_segment: BLOCK,
        tuning: Tuning {
            slow_for: Duration::MAX,
            endgame_permille: 0,
            ..Tuning::default()
        },
        ..support::settings()
    }
}

/// Backoff passes at once, in virtual time.
fn on_fake_time(settings: Settings) -> Setup {
    let clock: Arc<dyn ClockPort> = Arc::new(FakeClock::new(Timestamp(1_700_000_000)));
    Setup {
        settings,
        clock,
        ..Setup::default()
    }
}

/// Time moves only when every task waits, straight to the next timer.
fn on_paused_time(settings: Settings) -> Setup {
    let clock: Arc<dyn ClockPort> = Arc::new(PausedClock::default());
    Setup {
        settings,
        clock,
        ..Setup::default()
    }
}

fn on_real_time(settings: Settings) -> Setup {
    Setup {
        settings,
        ..Setup::default()
    }
}

/// The stream of the last block waits before its last chunk, so one
/// connection runs until the release.
fn held_at_end() -> GatedProtocol {
    GatedProtocol::gated_at(4 * BLOCK - CHUNK)
}

fn reset() -> AdapterFailure {
    AdapterFailure::new(JobErrorKind::Network, Retry::Transient, "reset")
}

/// A reply that asks for a minute's wait, which a paused clock passes once
/// every task waits.
fn busy_for_a_minute() -> AdapterFailure {
    let minute = Retry::TransientAfter(MINUTE);
    AdapterFailure::new(JobErrorKind::HttpStatus, minute, "HTTP 503")
}

/// A reply that asks for an hour's wait, which outlasts every test.
fn busy_for_an_hour() -> AdapterFailure {
    let hour = Retry::TransientAfter(Duration::from_secs(3600));
    AdapterFailure::new(JobErrorKind::HttpStatus, hour, "HTTP 503")
}

async fn add(fixture: &Fixture, url: &str, directory: Option<&str>) -> JobId {
    let add = AddJob {
        input: Locator::parse(url).expect("fixture URL"),
        directory: directory.map(|name| folder().join(name)),
        queue: None,
    };
    fixture.engine.add(add).await.expect("add").id
}

/// Polls until one of the job's connections waits to retry.
async fn until_retrying(fixture: &Fixture, id: JobId) {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let open = fixture.engine.connections(id).await.expect("connections");
        if open.connections.iter().any(|connection| connection.retries > 0) {
            return;
        }
        assert!(Instant::now() < deadline, "no connection retried: {open:?}");
        tokio::time::sleep(Duration::from_millis(2)).await;
    }
}

fn opens_at(fixture: &Fixture, range: &Range<u64>) -> usize {
    let opens = fixture.protocol.opens();
    opens.iter().filter(|open| *open == range).count()
}

fn has_waited(fixture: &Fixture) -> bool {
    fixture.events.events().into_iter().any(|event| {
        matches!(
            event,
            DomainEvent::JobState {
                current: State::Waiting,
                ..
            }
        )
    })
}

async fn has_part(fixture: &Fixture) -> bool {
    let target = TargetPath::new(folder().join("file.bin")).expect("absolute");
    let storage = &fixture.storage;
    let part = storage
        .prepare(&target, None, Preallocate::Auto)
        .await
        .expect("prepare");
    storage.read_at(&part, 0..1).await.is_ok()
}

#[tokio::test]
async fn a_failed_connection_retries_the_rest_of_its_range_while_the_others_run() {
    let rule = Break {
        offset: MIDWAY,
        times: 1,
        failure: reset(),
    };
    let setup = on_fake_time(splitting(4));
    let (fixture, breaking) = Fixture::start_breaking(setup, held_at_end(), rule).await;
    let id = add(&fixture, URL, None).await;

    until("the rest of the range reopened", || {
        opens_at(&fixture, &(MIDWAY..2 * BLOCK)) == 1
    })
    .await;
    fixture.protocol.release();
    fixture.wait_for_state(id, State::Complete).await;

    let mut opens = fixture.protocol.opens();
    opens.sort_by_key(|range| range.start);
    let blocks = [0..BLOCK, BLOCK..2 * BLOCK, MIDWAY..2 * BLOCK];
    let expected = [&blocks[..], &[2 * BLOCK..3 * BLOCK, 3 * BLOCK..4 * BLOCK]].concat();
    assert_eq!(opens, expected, "the retry fetched only the missing bytes");
    assert_eq!(breaking.probes(), 1, "the attempt never restarted");
    assert!(!has_waited(&fixture), "the job never waited as a whole");
    let file = fixture.storage.file(&folder().join("file.bin"));
    assert_eq!(file.as_deref(), Some(&body()[..]));
}

#[tokio::test]
async fn a_fatal_failure_of_one_connection_fails_the_job() {
    let expired = AdapterFailure::new(JobErrorKind::LinkExpired, Retry::Fatal, "403");
    let rule = Break {
        offset: MIDWAY,
        times: 1,
        failure: expired,
    };
    let setup = on_real_time(splitting(4));
    let (fixture, breaking) = Fixture::start_breaking(setup, held_at_end(), rule).await;
    let id = add(&fixture, URL, None).await;

    let failed = fixture.wait_for(id, |job| job.state.is_terminal()).await;

    let is_expired =
        matches!(failed.state, State::Failed(failure) if failure.kind == JobErrorKind::LinkExpired);
    assert!(is_expired, "{:?}", failed.state);
    assert_eq!(failed.error_message.as_deref(), Some("403"));
    assert_eq!(breaking.probes(), 1, "the job was not retried");
}

#[tokio::test]
async fn a_range_that_keeps_failing_fails_the_job_after_its_attempts() {
    let rule = Break {
        offset: MIDWAY,
        times: usize::MAX,
        failure: reset(),
    };
    let settings = Settings {
        max_attempts: 2,
        ..splitting(4)
    };
    let (fixture, breaking) = Fixture::start_breaking(on_fake_time(settings), held_at_end(), rule).await;
    let id = add(&fixture, URL, None).await;

    let failed = fixture.wait_for(id, |job| job.state.is_terminal()).await;

    let is_network = matches!(failed.state, State::Failed(failure) if failure.kind == JobErrorKind::Network);
    assert!(is_network, "{:?}", failed.state);
    assert_eq!(failed.error_message.as_deref(), Some("reset"));
    assert_eq!(opens_at(&fixture, &(MIDWAY..2 * BLOCK)), 2, "two retries");
    assert_eq!(breaking.probes(), 1, "the job did not start over");
}

#[tokio::test]
async fn a_connection_waiting_to_retry_frees_its_permit() {
    let settings = Settings {
        connections_global: 2,
        ..splitting(2)
    };
    let rule = Break {
        offset: BLOCK,
        times: 1,
        failure: busy_for_an_hour(),
    };
    let (fixture, _) = Fixture::start_breaking(on_real_time(settings), held_at_end(), rule).await;
    let first = add(&fixture, URL, None).await;
    until_retrying(&fixture, first).await;

    let second = add(&fixture, SECOND, Some("elsewhere")).await;

    fixture
        .wait_for(second, |job| job.completed_bytes >= 2 * BLOCK)
        .await;
    let job = fixture.engine.job(first).await.expect("job");
    assert_eq!(job.state, State::Active, "the first job still retries");
}

/// How a job is stopped while one of its connections waits to retry.
#[derive(Clone, Copy, Debug)]
enum Ending {
    Pause,
    Removal,
}

#[tokio::test(start_paused = true)]
async fn a_job_stops_cleanly_while_a_connection_waits_to_retry() {
    for ending in [Ending::Pause, Ending::Removal] {
        let rule = Break {
            offset: BLOCK,
            times: 1,
            failure: busy_for_a_minute(),
        };
        let setup = on_paused_time(splitting(2));
        let (fixture, _) = Fixture::start_breaking(setup, held_at_end(), rule).await;
        let id = add(&fixture, URL, None).await;
        until_retrying(&fixture, id).await;

        match ending {
            Ending::Pause => paused(&fixture, id).await,
            Ending::Removal => removed(&fixture, id).await,
        }
    }
}

/// Pauses the job, then shows it resumes to completion once the host's
/// `Retry-After` is over.
async fn paused(fixture: &Fixture, id: JobId) {
    fixture.engine.pause(id).await.expect("pause");
    let is_paused = |job: &JobRecord| {
        matches!(
            job.state,
            State::Paused {
                reason: PauseReason::User,
                ..
            }
        )
    };
    fixture.wait_for(id, is_paused).await;
    until("the connections closed", || fixture.protocol.live(URL) == 0).await;
    let open = fixture.engine.connections(id).await.expect("connections");
    assert!(open.connections.is_empty(), "{open:?}");

    fixture.protocol.release();
    fixture.engine.resume(id).await.expect("resume");
    tokio::time::sleep(MINUTE).await;
    fixture.wait_for_state(id, State::Complete).await;
    let file = fixture.storage.file(&folder().join("file.bin"));
    assert_eq!(file.as_deref(), Some(&body()[..]));
}

async fn removed(fixture: &Fixture, id: JobId) {
    fixture
        .engine
        .remove(id, Data::KeepFinished)
        .await
        .expect("remove");

    until("the connections closed", || fixture.protocol.live(URL) == 0).await;
    assert!(fixture.engine.job(id).await.is_err(), "the job is gone");
    assert!(!has_part(fixture).await, "its part is deleted");
}
