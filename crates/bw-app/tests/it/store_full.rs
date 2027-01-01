use std::path::PathBuf;
use std::sync::Arc;

use crate::support::gated_state::GatedState;
use crate::support::{BLOCK, Fixture, GatedProtocol, Setup, URL, folder, idle};
use bw_app::{AddJob, AppError};
use bw_core::bounded::Label;
use bw_core::ids::JobId;
use bw_core::job::{JobErrorKind, PauseReason, State};
use bw_core::locator::Locator;
use bw_core::ports::{DiskFull, JobRecord, StatePort, StateWrite};
use bw_testkit::fakes::{MemoryState, MemoryStorage};

const VOLUME: &str = "Macintosh HD";

const FULL: State = State::Paused {
    reason: PauseReason::DiskFull,
    resume_step: None,
};

fn data_folder() -> PathBuf {
    folder().join("data")
}

fn data_folder_full() -> DiskFull {
    DiskFull::data_folder(Some(Label::cut(VOLUME)))
}

fn add() -> AddJob {
    AddJob {
        input: Locator::parse(URL).expect("URL"),
        directory: None,
        queue: None,
    }
}

async fn kept(state: Arc<MemoryState>, protocol: GatedProtocol) -> (Fixture, Arc<GatedState>) {
    let port = Arc::new(GatedState::new(Arc::clone(&state)));
    port.kept_in(data_folder());
    let storage = MemoryStorage::default()
        .with_folder(folder())
        .with_free_space(data_folder(), VOLUME, 0);
    let setup = Setup {
        state,
        storage: Arc::new(storage),
        ..Setup::default()
    };
    let fixture = Fixture::start_over(setup, protocol, port.clone()).await;
    (fixture, port)
}

fn is_progress(write: &StateWrite) -> bool {
    matches!(write, StateWrite::PutJob(job) if job.status.state == State::Active && job.content.completed_bytes > 0)
}

/// Held paused in memory, while the store still has it running.
async fn held(state: Arc<MemoryState>) -> (Fixture, Arc<GatedState>, JobId) {
    let (fixture, port) = kept(state, GatedProtocol::gated_at(BLOCK)).await;
    let id = fixture.engine.add(add()).await.expect("add").id;
    let protocol = Arc::clone(&fixture.protocol);
    fixture
        .until("a stream at the gate", || protocol.at_gate() > 0)
        .await;
    port.fill_with(move |write| matches!(write, StateWrite::PutJob(job) if job.id == id));
    fixture.protocol.release();
    fixture.wait_for_state(id, FULL).await;
    (fixture, port, id)
}

async fn stored(fixture: &Fixture, id: JobId) -> JobRecord {
    let stored = fixture.state.job(id).await.expect("read");
    stored.expect("the job is stored")
}

#[tokio::test(start_paused = true)]
async fn a_progress_write_the_store_has_no_room_for_pauses_for_the_data_folder() {
    let (fixture, port) = kept(Arc::default(), GatedProtocol::open()).await;
    port.fill_with(is_progress);

    let id = fixture.engine.add(add()).await.expect("add").id;

    let paused = fixture.wait_for_state(id, FULL).await;
    assert_eq!(paused.errors.disk_full, Some(data_folder_full()));
    assert_eq!(paused.errors.disk_full.and_then(|full| full.needed_bytes), None);
    assert_eq!(stored(&fixture, id).await.status.state, FULL);
}

#[tokio::test(start_paused = true)]
async fn a_pause_the_store_has_no_room_for_is_held_with_no_transfer() {
    let (fixture, _port, id) = held(Arc::default()).await;
    idle().await;

    let job = fixture.engine.job(id).await.expect("job");
    assert_eq!((job.status.state, job.errors.disk_full), (FULL, Some(data_folder_full())));
    assert_eq!(stored(&fixture, id).await.status.state, State::Active);
    assert_eq!(fixture.protocol.live(URL), 0);
    let listed = fixture.engine.jobs().await.expect("jobs");
    assert_eq!(listed.iter().map(|job| job.status.state).collect::<Vec<_>>(), [FULL]);
}

#[tokio::test(start_paused = true)]
async fn once_the_store_has_room_the_held_pause_lands_and_the_job_resumes() {
    let (fixture, port, id) = held(Arc::default()).await;
    port.accept_batches();

    fixture.engine.resume(id).await.expect("resume");

    let done = fixture.wait_for_state(id, State::Complete).await;
    assert_eq!(done.errors.disk_full, None);
    assert_eq!(stored(&fixture, id).await.status.state, State::Complete);
}

#[tokio::test(start_paused = true)]
async fn a_held_pause_lost_at_exit_is_logged_and_the_next_start_queues_the_job() {
    let state = Arc::new(MemoryState::default());
    let (fixture, _port, id) = held(Arc::clone(&state)).await;
    let mut warnings = fixture.engine.warnings();

    fixture.engine.stop().await;

    let lines: Vec<String> = std::iter::from_fn(|| warnings.try_recv().ok()).collect();
    let lost = lines
        .iter()
        .any(|line| line.starts_with("store_pending_lost { count: 1 }"));
    assert!(lost, "{lines:?}");
    let restarted = Fixture::start_on(state, GatedProtocol::open()).await;
    restarted.wait_for_state(id, State::Complete).await;
}

#[tokio::test(start_paused = true)]
async fn an_add_the_store_has_no_room_for_is_refused_with_the_volume_and_nothing_added() {
    let (fixture, port) = kept(Arc::default(), GatedProtocol::open()).await;
    port.fill_with(|write| matches!(write, StateWrite::PutJob(_)));

    let refused = fixture.engine.add(add()).await;

    let volume = Some(Label::cut(VOLUME));
    assert!(
        matches!(&refused, Err(AppError::DataFolderFull { volume: named }) if *named == volume),
        "{refused:?}"
    );
    assert_eq!(fixture.engine.jobs().await.expect("jobs"), Vec::new());
}

#[tokio::test(start_paused = true)]
async fn a_progress_write_that_fails_on_disk_still_fails_the_job() {
    let (fixture, port) = kept(Arc::default(), GatedProtocol::open()).await;
    port.refuse_batches_with(is_progress);

    let id = fixture.engine.add(add()).await.expect("add").id;

    let failed = fixture
        .wait_for(id, |job| matches!(job.status.state, State::Failed(_)))
        .await;
    assert!(
        matches!(failed.status.state, State::Failed(failure) if failure.kind == JobErrorKind::Storage),
        "{:?}",
        failed.status.state
    );
    assert_eq!(failed.errors.disk_full, None);
}
