mod support;

use bw_app::{AddJob, Data};
use bw_core::job::{Failure, JobErrorKind, PauseReason, State};
use bw_core::locator::Locator;
use bw_core::log::LogEvent;
use bw_core::path::TargetPath;
use bw_core::ports::{
    AdapterFailure, DomainEvent, JobRecord, Preallocate, QueueRecord, Retry, StatePort, StateWrite,
    StoragePort,
};
use bw_core::request::RequestContext;
use bw_core::time::Timestamp;
use bw_testkit::fakes::MemoryState;
use std::sync::Arc;
use support::{BLOCK, Fixture, GatedProtocol, URL, body, folder, idle};

fn add() -> AddJob {
    AddJob {
        input: Locator::parse(URL).expect("fixture URL"),
        directory: None,
        queue: None,
    }
}

fn downloaded(fixture: &Fixture) -> Option<Vec<u8>> {
    fixture.storage.file(&folder().join("file.bin"))
}

#[tokio::test(start_paused = true)]
async fn an_added_job_downloads_to_completion() {
    let fixture = Fixture::start(GatedProtocol::open()).await;

    let job = fixture.engine.add(add()).await.expect("add");
    let done = fixture.wait_for_state(job.id, State::Complete).await;

    assert_eq!(downloaded(&fixture).as_deref(), Some(&body()[..]));
    assert_eq!(done.completed_bytes, body().len() as u64);
    assert_eq!(done.name, "file.bin");
    let states: Vec<State> = fixture
        .events
        .events()
        .into_iter()
        .filter_map(|event| match event {
            DomainEvent::JobState { current, .. } => Some(current),
            _ => None,
        })
        .collect();
    let expected = [
        State::Starting,
        State::Active,
        State::Verifying,
        State::PostProcessing {
            step: bw_core::job::StepIndex::FIRST,
        },
        State::Complete,
    ];
    assert_eq!(states, expected);
}

#[tokio::test(start_paused = true)]
async fn a_paused_job_resumes_from_its_checkpoint() {
    let fixture = Fixture::start(GatedProtocol::gated_at(2 * BLOCK)).await;
    let job = fixture.engine.add(add()).await.expect("add");
    fixture
        .wait_for(job.id, |job| job.completed_bytes == 2 * BLOCK)
        .await;

    let paused = fixture.engine.pause(job.id).await.expect("pause");
    assert!(matches!(
        paused.state,
        State::Paused {
            reason: PauseReason::User,
            ..
        }
    ));
    fixture.engine.resume(job.id).await.expect("resume");
    fixture.protocol.release();
    fixture.wait_for_state(job.id, State::Complete).await;

    assert_eq!(
        fixture.protocol.opens(),
        vec![0..4 * BLOCK, 2 * BLOCK..4 * BLOCK],
        "the second open did not resume at the checkpoint"
    );
    assert_eq!(downloaded(&fixture).as_deref(), Some(&body()[..]));
}

#[tokio::test(start_paused = true)]
async fn removing_a_running_job_deletes_it_and_its_part() {
    let fixture = Fixture::start(GatedProtocol::gated_at(BLOCK)).await;
    let job = fixture.engine.add(add()).await.expect("add");
    fixture.wait_for(job.id, |job| job.completed_bytes == BLOCK).await;

    fixture
        .engine
        .remove(job.id, Data::KeepFinished)
        .await
        .expect("remove");

    assert!(fixture.engine.jobs().await.expect("jobs").is_empty());
    let target = TargetPath::new(folder().join("file.bin")).expect("absolute");
    let fresh = fixture
        .storage
        .prepare(&target, None, Preallocate::Auto)
        .await
        .expect("prepare");
    let leftover = fixture.storage.read_at(&fresh, 0..1).await;
    assert!(leftover.is_err(), "the removed job's part kept its bytes");
}

#[tokio::test(start_paused = true)]
async fn a_job_keeps_what_the_probe_said_about_its_source() {
    let fixture = Fixture::start(GatedProtocol::open().without_ranges()).await;

    let job = fixture.engine.add(add()).await.expect("add");
    let done = fixture.wait_for_state(job.id, State::Complete).await;

    assert_eq!(done.mime.as_deref(), Some("application/octet-stream"));
    assert_eq!(done.has_ranges, Some(false));
}

#[tokio::test(start_paused = true)]
async fn a_transient_failure_waits_and_retries() {
    let protocol = GatedProtocol::open();
    protocol.fail_next_open(AdapterFailure::new(
        JobErrorKind::Network,
        Retry::Transient,
        "reset",
    ));
    let fixture = Fixture::start(protocol).await;

    let job = fixture.engine.add(add()).await.expect("add");
    fixture.wait_for_state(job.id, State::Complete).await;

    let waited = fixture.events.events().into_iter().any(|event| {
        matches!(
            event,
            DomainEvent::JobState {
                current: State::Waiting,
                ..
            }
        )
    });
    assert!(waited, "the job retried without waiting");
}

#[tokio::test(start_paused = true)]
async fn a_fatal_failure_fails_the_job_with_its_kind() {
    let protocol = GatedProtocol::open();
    protocol.fail_next_open(AdapterFailure::new(
        JobErrorKind::LinkExpired,
        Retry::Fatal,
        "403",
    ));
    let fixture = Fixture::start(protocol).await;

    let job = fixture.engine.add(add()).await.expect("add");
    let failed = fixture.wait_for(job.id, |job| job.state.is_terminal()).await;

    let expected = State::Failed(Failure {
        kind: JobErrorKind::LinkExpired,
        failed_step: None,
    });
    assert_eq!(failed.state, expected);
    assert_eq!(failed.error_message.as_deref(), Some("403"));
}

#[tokio::test(start_paused = true)]
async fn retrying_a_failed_job_drops_its_message() {
    let protocol = GatedProtocol::gated_at(BLOCK);
    protocol.fail_next_open(AdapterFailure::new(
        JobErrorKind::HttpStatus,
        Retry::Fatal,
        "example.com answered 500",
    ));
    let fixture = Fixture::start(protocol).await;
    let job = fixture.engine.add(add()).await.expect("add");
    fixture.wait_for(job.id, |job| job.state.is_terminal()).await;

    let retried = fixture.engine.retry(job.id, false).await.expect("retry");

    assert_eq!(retried.error_message, None);
}

fn active_job(queue: bw_core::ids::QueueId) -> JobRecord {
    JobRecord {
        id: bw_core::ids::JobId::from_parts(1, 2),
        queue,
        name: "file.bin".to_owned(),
        input: Locator::parse(URL).expect("fixture URL"),
        state: State::Active,
        directory: None,
        total_bytes: None,
        completed_bytes: 0,
        created_at: Timestamp(1),
        completed_at: None,
        error_message: None,
        error_detail: None,
        context_revision: 0,
        disk_full: None,
        mime: None,
        has_ranges: None,
        started_at: None,
        retry_at: None,
        elapsed_seconds: 0,
        position: 0,
        checksums: Vec::new(),
        mismatch_restarts: 0,
        max_connections: None,
        ignores_content_digest: false,
        has_seen_content_digest: false,
        category: bw_core::category::OTHER.to_owned(),
        is_category_chosen: false,
        is_folder_by_category: false,
    }
}

#[tokio::test(start_paused = true)]
async fn a_job_left_active_by_a_crash_runs_again() {
    let state = Arc::new(MemoryState::default());
    let queue = QueueRecord {
        id: bw_core::ids::QueueId::from_parts(1, 1),
        name: "Default".to_owned(),
        max_active: 3,
        directory: None,
        is_paused: false,
        position: 0,
        download_limit: None,
    };
    let interrupted = active_job(queue.id);
    let setting = StateWrite::PutSetting {
        key: "queues.default".to_owned(),
        value: queue.id.to_string(),
    };
    let writes = vec![
        StateWrite::PutQueue(queue),
        setting,
        StateWrite::put_job(interrupted.clone()),
    ];
    state.commit(writes).await.expect("seed");

    let fixture = Fixture::start_on(state, GatedProtocol::open()).await;

    fixture.wait_for_state(interrupted.id, State::Complete).await;
    assert_eq!(downloaded(&fixture).as_deref(), Some(&body()[..]));
    let events = fixture.logged(interrupted.id).await;
    assert_eq!(
        events[..2],
        [LogEvent::Interrupted, LogEvent::Started],
        "{events:?}"
    );
}

#[tokio::test(start_paused = true)]
async fn a_queue_runs_at_most_its_slots_at_once() {
    let fixture = Fixture::start(GatedProtocol::gated_at(BLOCK)).await;
    let mut ids = Vec::new();
    for _ in 0..5 {
        ids.push(fixture.engine.add(add()).await.expect("add").id);
    }
    idle().await;

    let jobs = fixture.engine.jobs().await.expect("jobs");
    let started: Vec<_> = jobs
        .iter()
        .filter(|job| job.state != State::Queued)
        .map(|job| job.id)
        .collect();

    assert_eq!(
        started,
        ids[..3].to_vec(),
        "the oldest three should hold the three slots"
    );
}

#[tokio::test(start_paused = true)]
async fn probe_reports_the_source_without_adding_a_job() {
    let fixture = Fixture::start(GatedProtocol::open()).await;

    let probe = fixture
        .engine
        .probe(
            Locator::parse(URL).expect("fixture URL"),
            RequestContext::default(),
        )
        .await
        .expect("probe");

    assert_eq!(probe.size, Some(body().len() as u64));
    assert!(fixture.engine.jobs().await.expect("jobs").is_empty());
}

#[tokio::test(start_paused = true)]
async fn an_input_no_adapter_handles_is_unsupported() {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    let file = Locator::from_path(&folder().join("local.iso")).expect("absolute");

    let refused = fixture
        .engine
        .add(AddJob {
            input: file.clone(),
            directory: None,
            queue: None,
        })
        .await;

    assert!(matches!(refused, Err(bw_app::AppError::Unsupported(_))));
    assert!(!fixture.engine.accepts(&file));
}
