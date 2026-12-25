use std::sync::Arc;

use crate::support::{BLOCK, Fixture, GatedProtocol, Setup, URL, folder};
use bw_app::AddJob;
use bw_core::bounded::Label;
use bw_core::job::{PauseReason, State};
use bw_core::locator::Locator;
use bw_core::ports::{DiskFull, JobRecord};
use bw_testkit::fakes::{MemoryState, MemoryStorage};

const AVAILABLE: u64 = 100_000;

fn shortfall() -> DiskFull {
    DiskFull {
        volume: Label::cut("Backup"),
        needed_bytes: Some(4 * BLOCK - AVAILABLE),
    }
}

/// The volume, without the room it lacks.
fn volume_only() -> DiskFull {
    DiskFull {
        volume: Label::cut("Backup"),
        needed_bytes: None,
    }
}

const FULL: State = State::Paused {
    reason: PauseReason::DiskFull,
    resume_step: None,
};

fn setup(state: Arc<MemoryState>, available_bytes: u64) -> Setup {
    let storage = MemoryStorage::default().with_free_space(folder(), "Backup", available_bytes);
    storage.fill_disk();
    Setup {
        state,
        storage: Arc::new(storage),
        ..Setup::default()
    }
}

async fn full_disk(setup: Setup) -> (Fixture, JobRecord) {
    full_disk_over(setup, GatedProtocol::open()).await
}

async fn full_disk_over(setup: Setup, protocol: GatedProtocol) -> (Fixture, JobRecord) {
    let fixture = Fixture::start_with(setup, protocol).await;
    let add = AddJob {
        input: Locator::parse(URL).expect("fixture URL"),
        directory: None,
        queue: None,
    };
    let job = fixture.engine.add(add).await.expect("add");
    let paused = fixture
        .wait_for(job.id, |job| matches!(job.state, State::Paused { .. }))
        .await;
    (fixture, paused)
}

#[tokio::test(start_paused = true)]
async fn a_full_disk_pause_names_the_volume_and_the_room_it_lacks() {
    let (_fixture, job) = full_disk(setup(Arc::default(), AVAILABLE)).await;

    assert_eq!(job.state, FULL);
    assert_eq!(job.disk_full, Some(shortfall()));
}

#[tokio::test(start_paused = true)]
async fn the_shortfall_survives_a_restart() {
    let state = Arc::new(MemoryState::default());
    let (first, job) = full_disk(setup(state.clone(), AVAILABLE)).await;
    first.engine.stop().await;

    let restarted = Fixture::start_on(state, GatedProtocol::open()).await;

    let reloaded = restarted.engine.job(job.id).await.expect("job survives");
    assert_eq!(reloaded.state, FULL);
    assert_eq!(reloaded.disk_full, Some(shortfall()));
}

#[tokio::test(start_paused = true)]
async fn a_volume_with_room_again_is_named_without_a_shortfall() {
    let (_fixture, job) = full_disk(setup(Arc::default(), 10 * BLOCK)).await;

    assert_eq!(job.state, FULL);
    assert_eq!(job.disk_full, Some(volume_only()));
}

#[tokio::test(start_paused = true)]
async fn a_job_of_unknown_size_names_the_volume_without_a_shortfall() {
    let protocol = GatedProtocol::open().without_size();
    let (_fixture, job) = full_disk_over(setup(Arc::default(), AVAILABLE), protocol).await;

    assert_eq!(job.state, FULL);
    assert_eq!(job.disk_full, Some(volume_only()));
}

#[tokio::test(start_paused = true)]
async fn resuming_drops_the_shortfall() {
    let (fixture, job) = full_disk(setup(Arc::default(), AVAILABLE)).await;
    assert_eq!(job.disk_full, Some(shortfall()));
    fixture.storage.free_disk();

    fixture.engine.resume(job.id).await.expect("resume");

    let resumed = fixture.wait_for(job.id, |job| job.state == State::Complete).await;
    assert_eq!(resumed.disk_full, None);
}

#[tokio::test(start_paused = true)]
async fn a_pause_by_the_person_drops_the_shortfall_and_resume_checks_the_disk_again() {
    let (fixture, job) = full_disk(setup(Arc::default(), AVAILABLE)).await;
    assert_eq!(job.disk_full, Some(shortfall()));

    let paused = fixture.engine.pause(job.id).await.expect("pause");

    let by_the_person = State::Paused {
        reason: PauseReason::User,
        resume_step: None,
    };
    assert_eq!(paused.state, by_the_person);
    assert_eq!(paused.disk_full, None, "the full disk no longer stands");
    fixture.storage.free_disk();
    fixture.engine.resume(job.id).await.expect("resume");
    let resumed = fixture.wait_for(job.id, |job| job.state == State::Complete).await;
    assert_eq!(resumed.disk_full, None);
}
