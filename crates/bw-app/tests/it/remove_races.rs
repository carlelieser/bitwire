//! A removal against what runs beside it (ARCHITECTURE §9.2): from the
//! moment a batch is marked, none of its jobs starts, resumes, or waits
//! out a retry, and only the jobs it takes off the list lose their data.

use std::sync::Arc;
use std::time::Duration;

use crate::support::gated_state::GatedState;
use crate::support::{Fixture, GatedProtocol, Setup, URL, idle, settings};
use bw_app::{AddJob, Data, Group, NewQueue, Removal, Settings, Skip};
use bw_core::ids::{JobId, QueueId};
use bw_core::job::{JobErrorKind, State};
use bw_core::locator::Locator;
use bw_core::ports::{AdapterFailure, DomainEvent, Retry, StateWrite};
use bw_testkit::fakes::MemoryState;

const OTHER: &str = "https://example.com/files/other.bin";
const THIRD: &str = "https://example.com/files/third.bin";
const KEEP: Removal = Removal {
    data: Data::Keep,
    expect: None,
};

pub(crate) fn add_to(url: &str, queue: Option<QueueId>) -> AddJob {
    AddJob {
        input: Locator::parse(url).expect("URL"),
        directory: None,
        queue,
    }
}

/// An engine storing through a gate, with a retry a minute after a failure.
pub(crate) async fn gated(protocol: GatedProtocol) -> (Fixture, Arc<GatedState>) {
    let state = Arc::new(MemoryState::default());
    let port = Arc::new(GatedState::new(Arc::clone(&state)));
    let setup = Setup {
        state,
        settings: Settings {
            retry_base: Duration::from_secs(60),
            retry_cap: Duration::from_secs(60),
            ..settings()
        },
        ..Setup::default()
    };
    let fixture = Fixture::start_over(setup, protocol, port.clone()).await;
    (fixture, port)
}

/// A queue of one slot, which `running` holds, with `queued` waiting behind it.
pub(crate) async fn one_slot_taken(fixture: &Fixture) -> (JobId, JobId) {
    let single = NewQueue {
        name: "Single".to_owned(),
        max_active: 1,
        directory: None,
        download_limit: None,
    };
    let queue = fixture.engine.create_queue(single).await.expect("queue").id;
    let running = fixture
        .engine
        .add(add_to(URL, Some(queue)))
        .await
        .expect("add")
        .id;
    fixture.wait_for_state(running, State::Active).await;
    let queued = fixture
        .engine
        .add(add_to(OTHER, Some(queue)))
        .await
        .expect("add")
        .id;
    (running, queued)
}

/// How many changes of state the engine published for `id`.
fn changes_of(fixture: &Fixture, id: JobId) -> usize {
    let is_its = |event: &DomainEvent| matches!(event, DomainEvent::JobState { job, .. } if *job == id);
    fixture
        .events
        .events()
        .iter()
        .filter(|event| is_its(event))
        .count()
}

#[tokio::test(start_paused = true)]
async fn a_slot_that_frees_while_a_batch_is_removed_starts_none_of_its_jobs() {
    let (fixture, port) = gated(GatedProtocol::held()).await;
    let (running, queued) = one_slot_taken(&fixture).await;
    let before = changes_of(&fixture, queued);
    let engine = fixture.engine.clone();
    let removal = Removal {
        data: Data::Delete,
        expect: Some(Group::Unfinished),
    };

    // The batch is marked, then waits at its read of its jobs while the
    // slot frees and the scheduler runs.
    port.hold_next_read_of(queued);
    let removing = tokio::spawn(async move { engine.remove_jobs(&[queued], removal).await });
    port.read_held().await;
    fixture.engine.pause(running).await.expect("pause");
    idle().await;
    port.release();
    let removed = removing.await.expect("task").expect("remove");

    assert_eq!(removed.jobs.done, [queued]);
    assert_eq!(
        changes_of(&fixture, queued),
        before,
        "the queued job never started"
    );
}

#[tokio::test(start_paused = true)]
async fn a_retry_that_falls_due_while_a_batch_is_removed_waits() {
    let protocol = GatedProtocol::open();
    let busy = AdapterFailure::new(JobErrorKind::HttpStatus, Retry::Transient, "HTTP 503");
    protocol.fail_next_open(busy);
    let (fixture, port) = gated(protocol).await;
    let id = fixture.engine.add(add_to(URL, None)).await.expect("add").id;
    fixture.wait_for_state(id, State::Waiting).await;
    let before = changes_of(&fixture, id);
    let engine = fixture.engine.clone();

    port.hold_next_read_of(id);
    let removing = tokio::spawn(async move { engine.remove_jobs(&[id], Removal::default()).await });
    port.read_held().await;
    tokio::time::advance(Duration::from_secs(61)).await;
    idle().await;
    port.release();
    let removed = removing.await.expect("task").expect("remove");

    assert_eq!(removed.jobs.done, [id]);
    assert_eq!(changes_of(&fixture, id), before, "the job never left Waiting");
}

#[tokio::test(start_paused = true)]
async fn one_job_removed_while_a_slot_frees_for_it_is_removed() {
    let (fixture, port) = gated(GatedProtocol::held()).await;
    let (running, queued) = one_slot_taken(&fixture).await;
    let before = changes_of(&fixture, queued);
    let engine = fixture.engine.clone();

    port.hold_next_read_of(queued);
    let removing = tokio::spawn(async move { engine.remove(queued, Data::KeepFinished).await });
    port.read_held().await;
    fixture.engine.pause(running).await.expect("pause");
    idle().await;
    port.release();

    let removed = removing.await.expect("task");
    assert!(removed.is_ok(), "{removed:?}");
    assert_eq!(changes_of(&fixture, queued), before, "it never started");
    assert!(fixture.engine.job(queued).await.is_err(), "it is gone");
}

#[tokio::test(start_paused = true)]
async fn a_job_its_removal_runs_on_refuses_a_pause_and_is_removed() {
    let (fixture, port) = gated(GatedProtocol::held()).await;
    let (_, queued) = one_slot_taken(&fixture).await;
    let engine = fixture.engine.clone();
    let removal = Removal {
        data: Data::Keep,
        expect: Some(Group::Unfinished),
    };

    port.hold_next_read_of(queued);
    let removing = tokio::spawn(async move { engine.remove_jobs(&[queued], removal).await });
    port.read_held().await;
    let paused = fixture.engine.pause(queued).await;
    port.release();
    let removed = removing.await.expect("task").expect("remove");

    assert!(
        matches!(paused, Err(bw_app::AppError::NotAllowed { .. })),
        "{paused:?}"
    );
    assert_eq!(removed.jobs.done, [queued], "still in the group confirmed");
    assert!(removed.jobs.skipped.is_empty(), "{:?}", removed.jobs.skipped);
}

#[tokio::test(start_paused = true)]
async fn a_refused_commit_moves_no_file_to_the_trash() {
    let (fixture, port) = gated(GatedProtocol::open()).await;
    let id = fixture.engine.add(add_to(URL, None)).await.expect("add").id;
    fixture.wait_for_state(id, State::Complete).await;
    let file = crate::support::folder().join("file.bin");
    port.refuse_batches_with(move |write| matches!(write, StateWrite::DeleteJob(job) if *job == id));
    let removal = Removal {
        data: Data::Delete,
        expect: Some(Group::Finished),
    };

    let refused = fixture.engine.remove_jobs(&[id], removal).await;

    assert!(matches!(refused, Err(bw_app::AppError::State(_))), "{refused:?}");
    assert_eq!(fixture.storage.trashed(&file), None, "nothing went to the Trash");
    assert!(fixture.storage.file(&file).is_some(), "the file is where it was");
    assert_eq!(
        fixture.engine.job(id).await.map(|job| job.state),
        Ok(State::Complete)
    );
}

#[tokio::test(start_paused = true)]
async fn a_slot_that_frees_while_a_queued_job_is_removed_goes_to_the_next() {
    let (fixture, port) = gated(GatedProtocol::held()).await;
    let (running, marked) = one_slot_taken(&fixture).await;
    let queue = fixture.engine.job(running).await.expect("job").queue;
    let next = fixture
        .engine
        .add(add_to(THIRD, Some(queue)))
        .await
        .expect("add")
        .id;
    let engine = fixture.engine.clone();

    port.hold_next_read_of(marked);
    let removing = tokio::spawn(async move { engine.remove_jobs(&[marked], KEEP).await });
    port.read_held().await;
    fixture.engine.pause(running).await.expect("pause");

    fixture.wait_for_state(next, State::Active).await;
    port.release();
    let removed = removing.await.expect("task").expect("remove");
    assert_eq!(removed.jobs.done, [marked]);
}

#[tokio::test(start_paused = true)]
async fn a_job_a_batch_gives_back_starts_in_the_slot_that_freed_meanwhile() {
    let (fixture, port) = gated(GatedProtocol::held()).await;
    let (running, kept) = one_slot_taken(&fixture).await;
    let engine = fixture.engine.clone();
    let finished_only = Removal {
        data: Data::Keep,
        expect: Some(Group::Finished),
    };

    port.hold_next_read_of(kept);
    let removing = tokio::spawn(async move { engine.remove_jobs(&[kept], finished_only).await });
    port.read_held().await;
    fixture.engine.pause(running).await.expect("pause");
    idle().await;
    port.release();
    let removed = removing.await.expect("task").expect("remove");

    assert_eq!(removed.jobs.skipped.len(), 1, "the unfinished job stayed");
    fixture.wait_for_state(kept, State::Active).await;
}

#[tokio::test(start_paused = true)]
async fn a_job_two_calls_remove_at_once_is_decided_by_the_first() {
    let (fixture, port) = gated(GatedProtocol::held()).await;
    let (_, queued) = one_slot_taken(&fixture).await;
    let engine = fixture.engine.clone();

    port.hold_next_read_of(queued);
    let first = tokio::spawn(async move { engine.remove_jobs(&[queued], KEEP).await });
    port.read_held().await;
    let second = fixture.engine.remove_jobs(&[queued], KEEP).await.expect("second");
    port.release();
    let first = first.await.expect("task").expect("first");

    assert_eq!(first.jobs.done, [queued]);
    assert_eq!(second.jobs.done, []);
    let reasons: Vec<Skip> = second.jobs.skipped.iter().map(|skip| skip.reason).collect();
    assert_eq!(reasons, [Skip::StateChanged]);
}

#[tokio::test(start_paused = true)]
async fn a_job_named_twice_in_one_call_is_removed_once() {
    let (fixture, _port) = gated(GatedProtocol::held()).await;
    let (_, queued) = one_slot_taken(&fixture).await;

    let removed = fixture
        .engine
        .remove_jobs(&[queued, queued], KEEP)
        .await
        .expect("remove");

    assert_eq!(removed.jobs.done, [queued]);
    assert!(removed.jobs.skipped.is_empty(), "{:?}", removed.jobs.skipped);
}
