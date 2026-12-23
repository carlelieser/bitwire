//! How `overwrite` replaces a file: the old one goes to the Trash, then the
//! download takes its name (ARCHITECTURE §7.5). Each failure is set up in
//! the fake storage before the job starts, so no order is left to chance.

mod support;

use std::sync::Arc;

use bw_app::{AddJob, Data, Settings};
use bw_core::job::{Failure, JobErrorKind, State};
use bw_core::locator::Locator;
use bw_core::path::{ConflictPolicy, TargetPath};
use bw_core::ports::{FailureDetail, JobRecord, Preallocate, StoragePort};
use bw_testkit::fakes::MemoryStorage;
use support::{Fixture, GatedProtocol, Setup, URL, body, folder, settings};

const THEIRS: &[u8] = b"someone else's file";

fn download() -> AddJob {
    AddJob {
        input: Locator::parse(URL).expect("URL"),
        directory: None,
        queue: None,
    }
}

fn target() -> TargetPath {
    TargetPath::new(folder().join("file.bin")).expect("absolute")
}

async fn overwriting(storage: MemoryStorage) -> Fixture {
    let setup = Setup {
        storage: Arc::new(storage.with_folder(folder())),
        settings: Settings {
            conflict: ConflictPolicy::Overwrite,
            ..settings()
        },
        ..Setup::default()
    };
    Fixture::start_with(setup, GatedProtocol::open()).await
}

fn with_theirs() -> MemoryStorage {
    let storage = MemoryStorage::default();
    storage.put_file(target().as_path(), THEIRS);
    storage
}

async fn settled(fixture: &Fixture, job: &JobRecord) -> JobRecord {
    fixture.wait_for(job.id, |job| job.state.is_terminal()).await
}

/// The first bytes of the part the job kept, which `prepare` reopens.
async fn kept_part(fixture: &Fixture) -> Vec<u8> {
    let storage: &dyn StoragePort = &*fixture.storage;
    let part = storage
        .prepare(&target(), None, Preallocate::None)
        .await
        .expect("prepare");
    let bytes = storage.read_at(&part, 0..8).await.expect("read");
    storage.close(part).await.expect("close");
    bytes.to_vec()
}

fn failed(kind: JobErrorKind) -> State {
    State::Failed(Failure {
        kind,
        failed_step: None,
    })
}

#[tokio::test(start_paused = true)]
async fn the_old_file_goes_to_the_trash_and_the_download_takes_its_name() {
    let fixture = overwriting(with_theirs()).await;

    let job = fixture.engine.add(download()).await.expect("add");

    let done = settled(&fixture, &job).await;
    assert_eq!((done.name.as_str(), done.state), ("file.bin", State::Complete));
    assert_eq!(
        fixture.storage.file(target().as_path()).as_deref(),
        Some(&body()[..])
    );
    assert_eq!(
        fixture.storage.trashed(target().as_path()).as_deref(),
        Some(THEIRS)
    );
}

#[tokio::test(start_paused = true)]
async fn a_folder_with_the_name_is_never_replaced_and_the_part_is_kept() {
    let fixture = overwriting(MemoryStorage::default().with_folder(target().as_path())).await;

    let job = fixture.engine.add(download()).await.expect("add");

    let done = settled(&fixture, &job).await;
    assert_eq!(done.state, failed(JobErrorKind::FileExists));
    assert_eq!(done.error_detail, Some(FailureDetail::FolderInTheWay));
    assert_eq!(fixture.storage.file(target().as_path()), None);
    assert_eq!(kept_part(&fixture).await, body()[..8]);
}

#[tokio::test(start_paused = true)]
async fn a_file_that_will_not_go_to_the_trash_stays_and_the_part_is_kept() {
    let storage = with_theirs();
    storage.fail_next("trash");
    let fixture = overwriting(storage).await;

    let job = fixture.engine.add(download()).await.expect("add");

    let done = settled(&fixture, &job).await;
    assert_eq!(done.state, failed(JobErrorKind::Storage));
    assert_eq!(fixture.storage.file(target().as_path()).as_deref(), Some(THEIRS));
    assert_eq!(kept_part(&fixture).await, body()[..8]);
}

#[tokio::test(start_paused = true)]
async fn a_stop_between_the_trash_and_the_move_is_finished_by_the_next_attempt() {
    let storage = with_theirs();
    storage.fail_next("finalize");
    let fixture = overwriting(storage).await;
    let job = fixture.engine.add(download()).await.expect("add");
    let stopped = settled(&fixture, &job).await;
    assert_eq!(stopped.state, failed(JobErrorKind::Storage));
    assert_eq!(
        fixture.storage.trashed(target().as_path()).as_deref(),
        Some(THEIRS)
    );
    let fetched = fixture.protocol.opens();

    fixture.engine.retry(job.id, false).await.expect("retry");

    let done = fixture.wait_for_state(job.id, State::Complete).await;
    assert_eq!(done.name, "file.bin");
    assert_eq!(
        fixture.storage.file(target().as_path()).as_deref(),
        Some(&body()[..])
    );
    assert_eq!(fixture.protocol.opens(), fetched, "the bytes were fetched again");
}

#[tokio::test(start_paused = true)]
async fn a_finished_job_whose_file_is_replaced_lets_go_of_it() {
    let fixture = overwriting(MemoryStorage::default()).await;
    let older = fixture.engine.add(download()).await.expect("add");
    settled(&fixture, &older).await;

    let newer = fixture.engine.add(download()).await.expect("add");
    let placed = settled(&fixture, &newer).await;
    let replaced = fixture.engine.job(older.id).await.expect("job");
    fixture
        .engine
        .remove(older.id, Data::Delete)
        .await
        .expect("remove");

    assert_eq!(
        (placed.name.as_str(), placed.state),
        ("file.bin", State::Complete)
    );
    assert!(replaced.is_file_replaced);
    assert!(!placed.is_file_replaced);
    assert_eq!(
        fixture.storage.file(target().as_path()).as_deref(),
        Some(&body()[..])
    );
}

#[tokio::test(start_paused = true)]
async fn a_finished_job_keeps_its_file_when_the_trash_will_not_take_it() {
    let fixture = overwriting(MemoryStorage::default()).await;
    let older = fixture.engine.add(download()).await.expect("add");
    settled(&fixture, &older).await;
    fixture.storage.fail_next("trash");

    let newer = fixture.engine.add(download()).await.expect("add");
    let stopped = settled(&fixture, &newer).await;

    assert_eq!(stopped.state, failed(JobErrorKind::Storage));
    let kept = fixture.engine.job(older.id).await.expect("job");
    assert!(!kept.is_file_replaced);
}
