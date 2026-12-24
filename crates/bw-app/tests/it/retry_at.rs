use std::sync::Arc;
use std::time::Duration;

use crate::support::{Fixture, GatedProtocol, PausedClock, Setup, URL, settings};
use bw_app::{AddJob, Settings};
use bw_core::ids::{JobId, QueueId};
use bw_core::job::{JobErrorKind, State};
use bw_core::locator::Locator;
use bw_core::ports::{AdapterFailure, JobRecord, QueueRecord, Retry, StatePort, StateWrite};
use bw_core::time::Timestamp;
use bw_testkit::fakes::MemoryState;

const NOW: i64 = 5_000;

fn add() -> AddJob {
    AddJob {
        input: Locator::parse(URL).expect("fixture URL"),
        directory: None,
        queue: None,
    }
}

fn busy_for(delay: Duration) -> AdapterFailure {
    AdapterFailure::new(JobErrorKind::HttpStatus, Retry::TransientAfter(delay), "HTTP 503")
}

/// A job that waits out `delay`, on a wall clock fixed at [`NOW`].
async fn waiting_for(delay: Duration) -> (Fixture, JobRecord) {
    let protocol = GatedProtocol::open();
    protocol.fail_next_open(busy_for(delay));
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
    let job = fixture.wait_for_state(id, State::Waiting).await;
    (fixture, job)
}

#[tokio::test(start_paused = true)]
async fn a_waiting_job_says_when_its_next_attempt_starts() {
    let (_fixture, job) = waiting_for(Duration::from_secs(30)).await;

    assert_eq!(job.retry_at, Some(Timestamp(NOW + 30)));
}

#[tokio::test(start_paused = true)]
async fn a_fraction_of_a_second_rounds_the_retry_time_up() {
    let (_fixture, job) = waiting_for(Duration::from_millis(30_200)).await;

    assert_eq!(job.retry_at, Some(Timestamp(NOW + 31)));
}

#[tokio::test(start_paused = true)]
async fn a_job_that_leaves_waiting_has_no_retry_time() {
    let (fixture, job) = waiting_for(Duration::from_secs(30)).await;

    let paused = fixture.engine.pause(job.id).await.expect("pause");

    assert_eq!(paused.retry_at, None);
    assert_eq!(fixture.engine.job(job.id).await.expect("job").retry_at, None);
}

/// A job a previous run left waiting for a retry time that has passed.
fn stale_waiting_job(queue: QueueId) -> JobRecord {
    JobRecord {
        id: JobId::from_parts(1, 2),
        queue,
        name: "file.bin".to_owned(),
        input: Locator::parse(URL).expect("fixture URL"),
        state: State::Waiting,
        directory: None,
        total_bytes: None,
        completed_bytes: 0,
        created_at: Timestamp(1),
        completed_at: None,
        completion: None,
        ages_from: None,
        ageing_at: None,
        error_message: None,
        error_detail: None,
        error_challenge: None,
        context_revision: 0,
        disk_full: None,
        mime: None,
        has_ranges: None,
        started_at: None,
        retry_at: Some(Timestamp(NOW - 100)),
        elapsed_seconds: 0,
        position: 0,
        checksums: Vec::new(),
        mismatch_restarts: 0,
        max_connections: None,
        download_limit: None,
        ignores_content_digest: false,
        has_seen_content_digest: false,
        category: bw_core::category::OTHER.to_owned(),
        is_category_chosen: false,
        is_folder_by_category: false,
        folder_kept: None,
        is_file_replaced: false,
        seeding: None,
        swarm: Default::default(),
        conflict: Default::default(),
    }
}

#[tokio::test(start_paused = true)]
async fn a_job_waiting_when_the_engine_stopped_queues_again_with_no_retry_time() {
    let state = Arc::new(MemoryState::default());
    let queue = QueueRecord {
        id: QueueId::from_parts(1, 1),
        name: "Default".to_owned(),
        max_active: 3,
        directory: None,
        is_paused: true,
        position: 0,
        download_limit: None,
    };
    let stale = stale_waiting_job(queue.id);
    let id = stale.id;
    let setting = StateWrite::PutSetting {
        key: "queues.default".to_owned(),
        value: queue.id.to_string(),
    };
    let writes = vec![StateWrite::PutQueue(queue), setting, StateWrite::put_job(stale)];
    state.commit(writes).await.expect("seed");

    let fixture = Fixture::start_on(state, GatedProtocol::open()).await;

    let job = fixture.engine.job(id).await.expect("job");
    assert_eq!((job.state, job.retry_at), (State::Queued, None));
}
