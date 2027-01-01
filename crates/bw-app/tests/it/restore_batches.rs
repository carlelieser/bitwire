use std::sync::Arc;
use std::time::Duration;

use crate::support::gated_state::GatedState;
use crate::support::{Fixture, GatedProtocol, Setup, URL, active_job};
use bw_app::{AddJob, AppError, BATCH, Data, Removal};
use bw_core::ids::{JobId, QueueId};
use bw_core::job::{PauseReason, State};
use bw_core::locator::Locator;
use bw_core::ports::{JobRecord, JobScheduling, JobSource, JobStatus, StatePort, StateWrite};
use bw_testkit::fakes::MemoryState;

const KEEP: Removal = Removal {
    data: Data::Keep,
    expect: None,
};

async fn gated() -> (Fixture, Arc<GatedState>) {
    let state = Arc::new(MemoryState::default());
    let port = Arc::new(GatedState::new(Arc::clone(&state)));
    let setup = Setup {
        state,
        ..Setup::default()
    };
    (
        Fixture::start_over(setup, GatedProtocol::open(), port.clone()).await,
        port,
    )
}

async fn seeded(fixture: &Fixture, queue: QueueId, count: u64) -> Vec<JobId> {
    let paused = State::Paused {
        reason: PauseReason::User,
        resume_step: None,
    };
    let records = (1..=count).map(|n| JobRecord {
        id: JobId::from_parts(n, u128::from(n)),
        source: JobSource {
            name: if n == 1 {
                "file.bin".to_owned()
            } else {
                format!("file-{n}.bin")
            },
            ..active_job(queue).source
        },
        scheduling: JobScheduling {
            position: i64::try_from(n).expect("small"),
            ..active_job(queue).scheduling
        },
        status: JobStatus {
            state: paused,
            ..active_job(queue).status
        },
        ..active_job(queue)
    });
    let ids = records.clone().map(|job| job.id).collect();
    fixture
        .state
        .commit(records.map(StateWrite::put_job).collect())
        .await
        .expect("seed");
    ids
}

fn add() -> AddJob {
    AddJob {
        input: Locator::parse(URL).expect("URL"),
        directory: None,
        queue: None,
    }
}

#[tokio::test(start_paused = true)]
async fn a_restore_that_fails_at_its_third_batch_brings_back_the_rest_when_asked_again() {
    let (fixture, port) = gated().await;
    let queue = fixture.engine.default_queue();
    let ids = seeded(&fixture, queue, 5 * BATCH as u64).await;
    let removed = fixture.engine.remove_jobs(&ids, KEEP).await.expect("remove");
    let undo = removed.undo.expect("undo");
    let third = ids[2 * BATCH];
    port.refuse_batches_with(move |write| matches!(write, StateWrite::PutJob(job) if job.id == third));

    let partly = fixture.engine.restore(undo).await.expect("two batches came back");

    assert_eq!(partly.jobs.len(), 2 * BATCH);
    assert_eq!(partly.remaining, 3 * BATCH);
    assert!(
        matches!(partly.failure, Some(AppError::State(_))),
        "{:?}",
        partly.failure
    );
    assert_eq!(fixture.engine.jobs().await.expect("jobs").len(), 2 * BATCH);

    port.accept_batches();
    let rest = fixture.engine.restore(undo).await.expect("the rest");
    assert_eq!((rest.jobs.len(), rest.remaining), (3 * BATCH, 0));
    assert_eq!(rest.failure, None);
    assert_eq!(fixture.engine.jobs().await.expect("jobs").len(), 5 * BATCH);
}

#[tokio::test(start_paused = true)]
async fn the_jobs_a_failed_restore_left_out_keep_their_names() {
    let (fixture, port) = gated().await;
    let queue = fixture.engine.default_queue();
    let ids = seeded(&fixture, queue, 2 * BATCH as u64).await;
    // `file.bin` is in the second batch to come back.
    let mut order = ids.clone();
    order.rotate_left(1);
    let removed = fixture.engine.remove_jobs(&order, KEEP).await.expect("remove");
    let undo = removed.undo.expect("undo");
    let named = ids[0];
    port.refuse_batches_with(move |write| matches!(write, StateWrite::PutJob(job) if job.id == named));
    tokio::time::advance(Duration::from_secs(50)).await;

    let partly = fixture.engine.restore(undo).await.expect("one batch came back");
    port.accept_batches();
    // Past the window the removal began with, inside the one its restore
    // started again.
    tokio::time::advance(Duration::from_secs(50)).await;
    let added = fixture.engine.add(add()).await.expect("add");

    assert_eq!((partly.jobs.len(), partly.remaining), (BATCH, BATCH));
    assert_eq!(
        added.source.name, "file (1).bin",
        "the name was free while its job was held"
    );
}

#[tokio::test(start_paused = true)]
async fn calls_that_add_to_one_removal_come_back_with_one_undo() {
    let (fixture, _port) = gated().await;
    let queue = fixture.engine.default_queue();
    let ids = seeded(&fixture, queue, 3).await;

    let first = fixture.engine.remove_jobs(&ids[..2], KEEP).await.expect("remove");
    let undo = first.undo.expect("undo");
    let second = fixture
        .engine
        .remove_jobs_into(&ids[2..], KEEP, Some(undo))
        .await
        .expect("remove into");

    assert_eq!(second.undo, Some(undo));
    let restored = fixture.engine.restore(undo).await.expect("restore");
    assert_eq!(restored.jobs.len(), 3);
}

#[tokio::test(start_paused = true)]
async fn a_restore_keeps_its_removal_open_past_the_window() {
    let (fixture, port) = gated().await;
    let queue = fixture.engine.default_queue();
    let ids = seeded(&fixture, queue, 2 * BATCH as u64).await;
    let removed = fixture.engine.remove_jobs(&ids, KEEP).await.expect("remove");
    let undo = removed.undo.expect("undo");
    port.hold_next_queues_read();
    let engine = fixture.engine.clone();
    let restoring = tokio::spawn(async move { engine.restore(undo).await });
    port.read_held().await;

    tokio::time::advance(Duration::from_secs(61)).await;
    port.release();
    let restored = restoring.await.expect("restore task").expect("restore");

    assert_eq!((restored.jobs.len(), restored.remaining), (2 * BATCH, 0));
    assert_eq!(fixture.engine.jobs().await.expect("jobs").len(), 2 * BATCH);
}

#[tokio::test(start_paused = true)]
async fn a_restore_that_stops_early_starts_the_window_again() {
    let (fixture, port) = gated().await;
    let queue = fixture.engine.default_queue();
    let ids = seeded(&fixture, queue, 2 * BATCH as u64).await;
    let removed = fixture.engine.remove_jobs(&ids, KEEP).await.expect("remove");
    let undo = removed.undo.expect("undo");
    let second = ids[BATCH];
    port.refuse_batches_with(move |write| matches!(write, StateWrite::PutJob(job) if job.id == second));
    tokio::time::advance(Duration::from_secs(50)).await;

    let partly = fixture.engine.restore(undo).await.expect("one batch came back");
    port.accept_batches();
    tokio::time::advance(Duration::from_secs(50)).await;
    let rest = fixture
        .engine
        .restore(undo)
        .await
        .expect("the window started again");

    assert!(partly.failure.is_some(), "an early stop said nothing");
    assert_eq!(partly.remaining, BATCH);
    assert_eq!((rest.jobs.len(), rest.remaining), (BATCH, 0));
}

#[tokio::test(start_paused = true)]
async fn a_call_dropped_before_its_batch_commits_keeps_the_names_it_removed() {
    let (fixture, port) = gated().await;
    let queue = fixture.engine.default_queue();
    let ids = seeded(&fixture, queue, 1).await;
    let engine = fixture.engine.clone();
    port.hold_next_read_of(ids[0]);
    let call = tokio::spawn(async move { engine.remove_jobs(&ids, KEEP).await });
    port.read_held().await;

    call.abort();
    port.release();
    crate::support::idle().await;
    let added = fixture.engine.add(add()).await.expect("add");

    assert_eq!(
        fixture.engine.jobs().await.expect("jobs").len(),
        1,
        "only the new job"
    );
    assert_eq!(added.source.name, "file (1).bin", "the removed job kept its name");
}
