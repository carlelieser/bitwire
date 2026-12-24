//! The job log in the engine: why a job waits, a connection's failure
//! stored with the next checkpoint and kept across a restart, and the log
//! leaving and coming back with its job.

use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::{Duration, Instant};

use crate::support::faulty_state::FaultyState;
use crate::support::splitting::{CHUNK, MIDWAY, add, reset, splitting_setup};
use crate::support::{BLOCK, Fixture, GatedProtocol, PausedClock, Setup, idle, settings};
use async_trait::async_trait;
use bw_app::{AppError, Data, Settings};
use bw_core::ids::JobId;
use bw_core::job::{JobErrorKind, State};
use bw_core::log::{LogEvent, LogLevel};
use bw_core::ports::{AdapterFailure, ClockPort, Retry, StatePort};
use bw_core::time::Timestamp;
use bw_testkit::fakes::MemoryState;

const NOW: i64 = 5_000;
fn busy() -> AdapterFailure {
    let retry = Retry::TransientAfter(Duration::from_secs(30));
    AdapterFailure::new(JobErrorKind::HttpStatus, retry, "HTTP 503")
}

async fn events(fixture: &Fixture, id: JobId) -> Vec<LogEvent> {
    fixture.logged(id).await
}

#[tokio::test(start_paused = true)]
async fn a_waiting_job_logs_why_and_until_when_at_the_clock_time() {
    let protocol = GatedProtocol::open();
    protocol.fail_next_open(busy());
    let setup = Setup {
        settings: Settings {
            retry_base: Duration::from_secs(60),
            retry_cap: Duration::from_secs(60),
            ..settings()
        },
        ..Setup::on_clock(Arc::new(PausedClock::with_wall_at(NOW)))
    };
    let fixture = Fixture::start_with(setup, protocol).await;
    let id = fixture.engine.add(add()).await.expect("add").id;
    fixture.wait_for_state(id, State::Waiting).await;

    let log = fixture.engine.job_and_log(id, None).await.expect("log").1;

    let last = log.entries.last().expect("entries").entry.clone();
    let retrying = LogEvent::Retrying {
        error: JobErrorKind::HttpStatus,
        message: "HTTP 503".to_owned(),
        retry_at: NOW + 30,
        is_truncated: false,
    };
    assert_eq!(last.event, retrying);
    assert_eq!(last.event.level(), LogLevel::Warning);
    assert!(log.entries.iter().all(|logged| logged.entry.at.0 == NOW));
}

#[tokio::test(start_paused = true)]
async fn a_connection_failure_is_stored_with_the_checkpoint_and_kept_across_a_restart() {
    let state = Arc::new(MemoryState::default());
    let held = GatedProtocol::gated_at(4 * BLOCK - CHUNK);
    let (fixture, _) = Fixture::start_breaking(splitting_setup(state.clone()), held, reset()).await;
    let id = fixture.engine.add(add()).await.expect("add").id;
    let reopened = || fixture.protocol.opens().contains(&(MIDWAY..2 * BLOCK));
    fixture.until("the failed range reopened", reopened).await;
    let is_failed = |event: &LogEvent| matches!(event, LogEvent::ConnectionFailed { error: JobErrorKind::Network, message, count: 1, .. } if message == "reset");
    assert!(
        !events(&fixture, id).await.iter().any(is_failed),
        "stored before a checkpoint"
    );

    fixture.engine.stop().await;
    let again = Setup {
        state,
        storage: fixture.storage.clone(),
        ..Setup::default()
    };
    let restarted = Fixture::start_with(again, GatedProtocol::open()).await;
    restarted.wait_for_state(id, State::Complete).await;

    let logged = events(&restarted, id).await;
    assert!(logged.iter().any(is_failed), "{logged:?}");
    assert_eq!(logged.last(), Some(&LogEvent::Completed));
}

#[tokio::test(start_paused = true)]
async fn a_connection_failure_outlives_a_checkpoint_that_failed_to_store_it() {
    let memory = Arc::new(MemoryState::default());
    let failing = Arc::new(FaultyState::refusing_a_failure_log(memory.clone()));
    let setup = Setup {
        settings: Settings {
            checkpoint_interval: Duration::from_secs(1),
            ..splitting_setup(memory.clone()).settings
        },
        ..splitting_setup(memory)
    };
    let held = GatedProtocol::gated_at(4 * BLOCK - CHUNK);
    let (fixture, _) = Fixture::start_breaking_on(setup, held, reset(), failing.clone()).await;
    let id = fixture.engine.add(add()).await.expect("add").id;
    fixture
        .until("a checkpoint failed", || failing.has_refused())
        .await;
    fixture.protocol.release();
    fixture
        .wait_for(id, |job| matches!(job.state, State::Failed(_)))
        .await;

    let logged = events(&fixture, id).await;
    let is_failed = |event: &LogEvent| matches!(event, LogEvent::ConnectionFailed { .. });
    assert!(logged.iter().any(is_failed), "{logged:?}");
}

#[tokio::test(start_paused = true)]
async fn a_job_and_its_log_are_read_as_one_change_left_them() {
    let memory = Arc::new(MemoryState::default());
    let held = Arc::new(FaultyState::holding_log_reads(memory.clone()));
    let setup = Setup {
        state: memory,
        ..Setup::default()
    };
    let fixture = Fixture::start_over(setup, GatedProtocol::held(), held.clone()).await;
    let id = fixture.engine.add(add()).await.expect("add").id;
    fixture.wait_for_state(id, State::Active).await;
    fixture.engine.pause(id).await.expect("pause");
    let engine = fixture.engine.clone();
    let read = tokio::spawn(async move { engine.job_and_log(id, None).await });
    idle().await;
    let engine = fixture.engine.clone();
    let resumed = tokio::spawn(async move { engine.resume(id).await });
    idle().await;

    held.open_log_reads();

    let (job, log) = read.await.expect("read").expect("job and log");
    resumed.await.expect("resume").expect("resumed");
    let last = log.entries.last().expect("entries").entry.event.clone();
    let is_paused = matches!(job.state, State::Paused { .. });
    let logs_paused = matches!(last, LogEvent::Paused { .. });
    assert_eq!(is_paused, logs_paused, "{:?} with {last:?} last", job.state);
}

#[tokio::test(start_paused = true)]
async fn a_checkpoint_goes_ahead_while_a_log_read_waits() {
    let memory = Arc::new(MemoryState::default());
    let held = Arc::new(FaultyState::holding_log_reads(memory.clone()));
    let setup = Setup {
        state: memory,
        settings: Settings {
            checkpoint_interval: Duration::from_secs(1),
            ..settings()
        },
        ..Setup::default()
    };
    let fixture = Fixture::start_over(setup, GatedProtocol::gated_at(2 * BLOCK), held.clone()).await;
    let id = fixture.engine.add(add()).await.expect("add").id;
    fixture.wait_for_state(id, State::Active).await;
    let engine = fixture.engine.clone();
    let read = tokio::spawn(async move { engine.job_and_log(id, None).await });
    idle().await;

    let stored = fixture.wait_for(id, |job| job.completed_bytes >= 2 * BLOCK).await;

    held.open_log_reads();
    read.await.expect("read").expect("job and log");
    assert!(stored.completed_bytes >= 2 * BLOCK);
}

#[tokio::test(start_paused = true)]
async fn the_log_leaves_with_its_job_and_comes_back_with_undo() {
    let fixture = Fixture::start(GatedProtocol::held()).await;
    let id = fixture.engine.add(add()).await.expect("add").id;
    fixture.wait_for_state(id, State::Active).await;
    fixture.engine.pause(id).await.expect("pause");
    let before = fixture.engine.job_and_log(id, None).await.expect("log").1;

    let removed = fixture.engine.remove(id, Data::Keep).await.expect("remove");
    let gone = fixture.state.job_log(id, None).await.expect("log");
    let undo = fixture.engine.keep_for_undo(removed.into_iter().collect());
    fixture
        .engine
        .restore(undo.expect("undo"))
        .await
        .expect("restore");

    assert_eq!(gone.entries, Vec::new(), "the log outlived its job");
    assert_eq!(fixture.engine.job_and_log(id, None).await.expect("log").1, before);
}

#[tokio::test(start_paused = true)]
async fn a_forgotten_job_leaves_no_log() {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    let id = fixture.engine.add(add()).await.expect("add").id;
    fixture.wait_for_state(id, State::Complete).await;

    fixture.engine.forget(id).await.expect("forget");

    let unknown = fixture.engine.job_and_log(id, None).await;
    assert!(matches!(unknown, Err(AppError::UnknownJob(_))), "{unknown:?}");
    assert_eq!(
        fixture.state.job_log(id, None).await.expect("log").entries,
        Vec::new()
    );
}

/// Paused time whose wall clock moves a second at every read, so two reads
/// for one change would disagree.
#[derive(Debug)]
struct TickingClock {
    paused: Arc<PausedClock>,
    wall: AtomicI64,
}

#[async_trait]
impl ClockPort for TickingClock {
    fn now(&self) -> Instant {
        self.paused.now()
    }

    fn wall(&self) -> Timestamp {
        Timestamp(self.wall.fetch_add(1, Ordering::SeqCst))
    }

    fn since_boot(&self) -> Duration {
        self.paused.since_boot()
    }

    async fn sleep(&self, duration: Duration) {
        self.paused.sleep(duration).await;
    }
}

#[tokio::test(start_paused = true)]
async fn a_change_is_logged_at_the_time_it_is_stamped_with() {
    let paused = Arc::new(PausedClock::default());
    let clock = TickingClock {
        paused: paused.clone(),
        wall: AtomicI64::new(NOW),
    };
    let setup = Setup {
        clock: Arc::new(clock),
        ..Setup::on_clock(paused)
    };
    let fixture = Fixture::start_with(setup, GatedProtocol::open()).await;
    let id = fixture.engine.add(add()).await.expect("add").id;
    fixture.wait_for_state(id, State::Complete).await;

    let job = fixture.engine.job(id).await.expect("job");
    let log = fixture.engine.job_and_log(id, None).await.expect("log").1;

    let at = |event: &LogEvent| {
        let found = log.entries.iter().find(|logged| &logged.entry.event == event);
        found.map(|logged| logged.entry.at)
    };
    assert_eq!(at(&LogEvent::Added), Some(job.created_at));
    assert_eq!(at(&LogEvent::Completed), job.completed_at);
}
