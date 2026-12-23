//! Undo for removed jobs: what comes back, from where, and for how long.
//! Time is paused, so the undo window closes at the moment the test moves
//! the clock to.

mod support;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use bw_app::{AddJob, AppError, Data, NewQueue, Settings};
use bw_core::ids::{JobId, QueueId};
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::path::{ConflictPolicy, TargetPath};
use bw_core::ports::{Preallocate, StoragePort};
use bw_testkit::fakes::{MemoryState, MemoryStorage};
use bytes::Bytes;
use support::{BLOCK, Fixture, GatedProtocol, Setup, URL, body, folder, settings};

const WINDOW: Duration = Duration::from_secs(60);

struct Undo {
    fixture: Fixture,
}

impl Undo {
    async fn start(protocol: GatedProtocol) -> Self {
        Self::start_with(Setup::default(), protocol).await
    }

    async fn start_with(setup: Setup, protocol: GatedProtocol) -> Self {
        let setup = Setup {
            settings: Settings {
                undo_window: WINDOW,
                ..settings()
            },
            ..setup
        };
        let fixture = Fixture::start_with(setup, protocol).await;
        Self { fixture }
    }

    async fn add(&self, queue: Option<QueueId>) -> JobId {
        let add = AddJob {
            input: Locator::parse(URL).expect("URL"),
            directory: None,
            queue,
        };
        self.fixture.engine.add(add).await.expect("add").id
    }

    async fn finished(&self) -> JobId {
        let id = self.add(None).await;
        self.fixture.wait_for_state(id, State::Complete).await;
        id
    }

    /// Removes the job and keeps it for Undo.
    async fn remove(&self, id: JobId, data: Data) -> bw_core::ids::RemovalId {
        let engine = &self.fixture.engine;
        let removed = engine.remove(id, data).await.expect("remove");
        let removed = removed.expect("the removal can be undone");
        engine.keep_for_undo(vec![removed]).expect("kept")
    }
}

fn path() -> PathBuf {
    folder().join("file.bin")
}

/// A finished file at `path()` that no job made.
async fn file_at_path(storage: &MemoryStorage, data: &'static [u8]) {
    let target = TargetPath::new(path()).expect("absolute");
    let part = storage
        .prepare(&target, None, Preallocate::Auto)
        .await
        .expect("prepare");
    storage
        .write_at(&part, 0, Bytes::from_static(data))
        .await
        .expect("write");
    storage
        .finalize(part, ConflictPolicy::Fail)
        .await
        .expect("finalize");
}

#[tokio::test(start_paused = true)]
async fn a_removed_job_comes_back_as_it_was() {
    let undo = Undo::start(GatedProtocol::open()).await;
    let id = undo.finished().await;
    let before = undo.fixture.engine.job(id).await.expect("job");
    let removal = undo.remove(id, Data::KeepFinished).await;
    assert_eq!(undo.fixture.engine.job(id).await, Err(AppError::UnknownJob(id)));

    let restored = undo.fixture.engine.restore(removal).await.expect("restore");

    assert_eq!(restored.jobs, vec![before.clone()]);
    assert_eq!(restored.files_not_restored, Vec::<JobId>::new());
    assert_eq!(undo.fixture.engine.job(id).await, Ok(before));
    assert_eq!(undo.fixture.storage.file(&path()).as_deref(), Some(&body()[..]));
}

#[tokio::test(start_paused = true)]
async fn a_trashed_file_comes_back_from_the_trash() {
    let undo = Undo::start(GatedProtocol::open()).await;
    let id = undo.finished().await;
    let removal = undo.remove(id, Data::Delete).await;
    assert_eq!(undo.fixture.storage.file(&path()), None);

    let restored = undo.fixture.engine.restore(removal).await.expect("restore");

    assert_eq!(restored.files_not_restored, Vec::<JobId>::new());
    assert_eq!(undo.fixture.storage.file(&path()).as_deref(), Some(&body()[..]));
    assert_eq!(undo.fixture.storage.trashed(&path()), None);
}

#[tokio::test(start_paused = true)]
async fn a_file_stays_in_the_trash_rather_than_replace_one_that_took_its_name() {
    let undo = Undo::start(GatedProtocol::open()).await;
    let id = undo.finished().await;
    let removal = undo.remove(id, Data::Delete).await;
    file_at_path(&undo.fixture.storage, b"someone else's").await;

    let restored = undo.fixture.engine.restore(removal).await.expect("restore");

    assert_eq!(restored.files_not_restored, vec![id]);
    assert_eq!(restored.jobs[0].id, id);
    let kept = undo.fixture.storage.file(&path());
    assert_eq!(kept.as_deref(), Some(&b"someone else's"[..]));
    assert_eq!(
        undo.fixture.storage.trashed(&path()).as_deref(),
        Some(&body()[..])
    );
}

#[tokio::test(start_paused = true)]
async fn a_trash_that_gives_nothing_back_still_returns_the_job() {
    let storage = MemoryStorage::default().with_folder(folder()).with_final_trash();
    let setup = Setup {
        storage: Arc::new(storage),
        ..Setup::default()
    };
    let undo = Undo::start_with(setup, GatedProtocol::open()).await;
    let id = undo.finished().await;
    let removal = undo.remove(id, Data::Delete).await;

    let restored = undo.fixture.engine.restore(removal).await.expect("restore");

    assert_eq!(restored.files_not_restored, vec![id]);
    assert_eq!(
        undo.fixture.engine.job(id).await.map(|job| job.state),
        Ok(State::Complete)
    );
    assert_eq!(
        undo.fixture.storage.trashed(&path()).as_deref(),
        Some(&body()[..])
    );
}

#[tokio::test(start_paused = true)]
async fn a_kept_part_comes_back_queued_and_resumes() {
    let undo = Undo::start(GatedProtocol::gated_at(2 * BLOCK)).await;
    let id = undo.add(None).await;
    undo.fixture
        .wait_for(id, |job| job.completed_bytes >= 2 * BLOCK)
        .await;
    let removal = undo.remove(id, Data::Keep).await;

    let restored = undo.fixture.engine.restore(removal).await.expect("restore");
    undo.fixture.protocol.release();

    assert_eq!(restored.jobs[0].state, State::Queued);
    assert!(restored.jobs[0].completed_bytes >= 2 * BLOCK);
    undo.fixture.wait_for_state(id, State::Complete).await;
    assert_eq!(undo.fixture.storage.file(&path()).as_deref(), Some(&body()[..]));
}

#[tokio::test(start_paused = true)]
async fn deleting_unfinished_data_is_final() {
    let undo = Undo::start(GatedProtocol::gated_at(2 * BLOCK)).await;
    let id = undo.add(None).await;
    undo.fixture
        .wait_for(id, |job| job.completed_bytes >= 2 * BLOCK)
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

    assert_eq!(second.name, "file (1).bin");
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
