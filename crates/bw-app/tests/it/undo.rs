//! Time is paused, so the undo window closes at the moment the test moves the
//! clock to.

use std::sync::Arc;
use std::time::Duration;

use crate::support::undo::{Undo, WINDOW, path};
use crate::support::{BLOCK, GatedProtocol, Setup, body};
use bw_app::{AppError, Data, NewQueue};
use bw_core::ids::JobId;
use bw_core::job::State;
use bw_core::ports::JobRecord;
use bw_core::ports::JobRetention;
use bw_testkit::fakes::MemoryState;

#[tokio::test(start_paused = true)]
async fn a_removed_job_comes_back_as_it_was() {
    let undo = Undo::start(GatedProtocol::open()).await;
    let id = undo.finished().await;
    let before = undo.fixture.engine.job(id).await.expect("job");
    let removal = undo.remove(id, Data::KeepFinished).await;
    assert_eq!(undo.fixture.engine.job(id).await, Err(AppError::UnknownJob(id)));

    let restored = undo.fixture.engine.restore(removal).await.expect("restore");

    // Last in the completion order, as if just completed.
    let before = JobRecord {
        retention: JobRetention {
            completion: before.retention.completion.map(|place| place + 1),
            ..before.clone().retention
        },
        ..before
    };
    assert_eq!(restored.jobs, vec![before.clone()]);
    assert_eq!(restored.files_not_restored, Vec::<JobId>::new());
    assert_eq!(undo.fixture.engine.job(id).await, Ok(before));
    assert_eq!(undo.fixture.storage.file(&path()).as_deref(), Some(&body()[..]));
}

#[tokio::test(start_paused = true)]
async fn a_kept_part_comes_back_queued_and_resumes() {
    let undo = Undo::start(GatedProtocol::gated_at(2 * BLOCK)).await;
    let id = undo.add(None).await;
    undo.fixture
        .wait_for(id, |job| job.content.completed_bytes >= 2 * BLOCK)
        .await;
    let removal = undo.remove(id, Data::Keep).await;

    let restored = undo.fixture.engine.restore(removal).await.expect("restore");
    undo.fixture.protocol.release();

    assert_eq!(restored.jobs[0].status.state, State::Queued);
    assert!(restored.jobs[0].content.completed_bytes >= 2 * BLOCK);
    undo.fixture.wait_for_state(id, State::Complete).await;
    assert_eq!(undo.fixture.storage.file(&path()).as_deref(), Some(&body()[..]));
}

#[tokio::test(start_paused = true)]
async fn deleting_unfinished_data_is_final() {
    let undo = Undo::start(GatedProtocol::gated_at(2 * BLOCK)).await;
    let id = undo.add(None).await;
    undo.fixture
        .wait_for(id, |job| job.content.completed_bytes >= 2 * BLOCK)
        .await;

    let removed = undo.fixture.engine.remove(id, Data::KeepFinished).await;

    assert!(matches!(removed, Ok(None)), "{removed:?}");
}

#[tokio::test(start_paused = true)]
async fn the_undo_window_closes_on_the_engine_clock() {
    let undo = Undo::start(GatedProtocol::open()).await;
    let id = undo.finished().await;
    let removal = undo.remove(id, Data::KeepFinished).await;
    tokio::time::advance(WINDOW - Duration::from_millis(1)).await;
    undo.fixture
        .engine
        .restore(removal)
        .await
        .expect("restore just in time");

    let removal = undo.remove(id, Data::KeepFinished).await;
    tokio::time::advance(WINDOW).await;
    let late = undo.fixture.engine.restore(removal).await;

    assert_eq!(late, Err(AppError::UnknownRemoval(removal)));
    assert_eq!(undo.fixture.engine.job(id).await, Err(AppError::UnknownJob(id)));
}

#[tokio::test(start_paused = true)]
async fn a_removal_comes_back_once() {
    let undo = Undo::start(GatedProtocol::open()).await;
    let id = undo.finished().await;
    let removal = undo.remove(id, Data::KeepFinished).await;
    undo.fixture.engine.restore(removal).await.expect("restore");

    let again = undo.fixture.engine.restore(removal).await;

    assert_eq!(again, Err(AppError::UnknownRemoval(removal)));
}

#[tokio::test(start_paused = true)]
async fn a_removed_job_keeps_its_name_while_undo_can_bring_it_back() {
    let undo = Undo::start(GatedProtocol::open()).await;
    let first = undo.finished().await;
    let removal = undo.remove(first, Data::Delete).await;

    let second = undo.add(None).await;
    let second = undo.fixture.wait_for_state(second, State::Complete).await;
    let restored = undo.fixture.engine.restore(removal).await.expect("restore");

    assert_eq!(second.source.name, "file (1).bin");
    assert_eq!(restored.files_not_restored, Vec::<JobId>::new());
    assert_eq!(undo.fixture.storage.file(&path()).as_deref(), Some(&body()[..]));
}

#[tokio::test(start_paused = true)]
async fn a_job_returns_to_its_place_and_to_the_default_queue_if_its_own_is_gone() {
    let undo = Undo::start(GatedProtocol::open()).await;
    let new = NewQueue {
        name: "Night".to_owned(),
        max_active: 1,
        ..NewQueue::default()
    };
    let night = undo.fixture.engine.create_queue(new).await.expect("queue").id;
    let first = undo.add(Some(night)).await;
    let second = undo.add(None).await;
    undo.fixture.wait_for_state(first, State::Complete).await;
    undo.fixture.wait_for_state(second, State::Complete).await;
    let removal = undo.remove(first, Data::KeepFinished).await;
    undo.fixture
        .engine
        .remove_queue(night)
        .await
        .expect("remove queue");

    let restored = undo.fixture.engine.restore(removal).await.expect("restore");

    let default = undo.fixture.engine.default_queue();
    assert_eq!(restored.jobs[0].queue, default);
    let order: Vec<JobId> = undo
        .fixture
        .engine
        .jobs()
        .await
        .expect("jobs")
        .iter()
        .map(|job| job.id)
        .collect();
    assert_eq!(order, vec![first, second]);
}

#[tokio::test(start_paused = true)]
async fn an_engine_that_stops_makes_its_removals_final() {
    let state = Arc::new(MemoryState::default());
    let setup = Setup {
        state: state.clone(),
        ..Setup::default()
    };
    let undo = Undo::start_with(setup, GatedProtocol::open()).await;
    let storage = undo.fixture.storage.clone();
    let id = undo.finished().await;
    let removal = undo.remove(id, Data::Delete).await;
    undo.fixture.engine.stop().await;

    let setup = Setup {
        state,
        storage: storage.clone(),
        ..Setup::default()
    };
    let next = Undo::start_with(setup, GatedProtocol::open()).await;
    let restored = next.fixture.engine.restore(removal).await;

    assert_eq!(restored, Err(AppError::UnknownRemoval(removal)));
    assert_eq!(next.fixture.engine.job(id).await, Err(AppError::UnknownJob(id)));
    assert_eq!(storage.trashed(&path()).as_deref(), Some(&body()[..]));
}
