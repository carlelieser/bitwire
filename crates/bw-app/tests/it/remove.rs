use std::path::PathBuf;
use std::time::Duration;

use crate::support::{BLOCK, Fixture, GatedProtocol, Setup, URL, body, folder, settings};
use bw_app::{AddJob, AppError, Data, Settings};
use bw_core::ids::JobId;
use bw_core::job::{JobErrorKind, State};
use bw_core::locator::Locator;
use bw_core::path::TargetPath;
use bw_core::ports::{AdapterFailure, Preallocate, Retry, StorageErrorKind, StoragePort};

fn path() -> PathBuf {
    folder().join("file.bin")
}

async fn added(fixture: &Fixture) -> JobId {
    let add = AddJob {
        input: Locator::parse(URL).expect("URL"),
        directory: None,
        queue: None,
    };
    fixture.engine.add(add).await.expect("add").id
}

async fn finished() -> (Fixture, JobId) {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    let id = added(&fixture).await;
    fixture.wait_for_state(id, State::Complete).await;
    (fixture, id)
}

async fn halfway() -> (Fixture, JobId) {
    let fixture = Fixture::start(GatedProtocol::gated_at(2 * BLOCK)).await;
    let id = added(&fixture).await;
    fixture.wait_for(id, |job| job.completed_bytes >= 2 * BLOCK).await;
    (fixture, id)
}

/// Whether the part file still has bytes.
async fn has_part(fixture: &Fixture) -> bool {
    let target = TargetPath::new(path()).expect("absolute");
    let part = fixture
        .storage
        .prepare(&target, None, Preallocate::Auto)
        .await
        .expect("prepare");
    fixture.storage.read_at(&part, 0..1).await.is_ok()
}

#[tokio::test(start_paused = true)]
async fn a_finished_file_goes_to_the_trash_only_when_asked() {
    for data in [Data::Keep, Data::KeepFinished] {
        let (fixture, id) = finished().await;
        fixture.engine.remove(id, data).await.expect("remove");
        assert_eq!(fixture.storage.file(&path()).as_deref(), Some(&body()[..]));
    }

    let (fixture, id) = finished().await;
    fixture.engine.remove(id, Data::Delete).await.expect("remove");

    assert_eq!(fixture.storage.file(&path()), None);
    assert_eq!(fixture.storage.trashed(&path()).as_deref(), Some(&body()[..]));
}

#[tokio::test(start_paused = true)]
async fn a_file_that_is_already_gone_does_not_keep_the_job() {
    let (fixture, id) = finished().await;
    let target = TargetPath::new(path()).expect("absolute");
    fixture.storage.trash(&target).await.expect("trash");

    fixture.engine.remove(id, Data::Delete).await.expect("remove");

    assert_eq!(fixture.engine.job(id).await, Err(AppError::UnknownJob(id)));
}

#[tokio::test(start_paused = true)]
async fn an_unfinished_part_is_deleted_unless_kept() {
    for (data, is_kept) in [
        (Data::Keep, true),
        (Data::KeepFinished, false),
        (Data::Delete, false),
    ] {
        let (fixture, id) = halfway().await;
        fixture.engine.remove(id, data).await.expect("remove");
        assert_eq!(has_part(&fixture).await, is_kept, "{data:?}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_job_waiting_to_retry_leaves_no_part() {
    let setup = Setup {
        settings: Settings {
            retry_base: Duration::from_secs(60),
            retry_cap: Duration::from_secs(60),
            ..settings()
        },
        ..Setup::default()
    };
    let fixture = Fixture::start_with(setup, GatedProtocol::gated_at(2 * BLOCK)).await;
    let id = added(&fixture).await;
    fixture.wait_for(id, |job| job.completed_bytes >= 2 * BLOCK).await;
    fixture.engine.pause(id).await.expect("pause");
    let reset = AdapterFailure::new(JobErrorKind::Network, Retry::Transient, "reset");
    fixture.protocol.fail_next_open(reset);
    fixture.engine.resume(id).await.expect("resume");
    fixture.wait_for_state(id, State::Waiting).await;

    fixture
        .engine
        .remove(id, Data::KeepFinished)
        .await
        .expect("remove");

    assert!(!has_part(&fixture).await);
}

#[tokio::test(start_paused = true)]
async fn a_part_already_gone_is_not_listed_as_kept() {
    let (fixture, id) = halfway().await;
    fixture
        .storage
        .fail_next_with("discard", StorageErrorKind::NotFound);

    let removed = fixture
        .engine
        .remove_jobs(&[id], bw_app::Removal::default())
        .await
        .expect("remove");

    assert_eq!(removed.jobs.done, [id]);
    assert_eq!(removed.data_kept, [], "nothing was left to keep");
    assert_eq!(removed.undo, None, "its data is gone, so the removal is final");
}
