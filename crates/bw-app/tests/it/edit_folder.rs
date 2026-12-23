//! `job.update` checks that the new folder can be written to before it
//! changes the job, whether or not the job has a file on disk yet.

mod support;

use std::path::PathBuf;
use std::sync::Arc;

use bw_app::{AddJob, AppError, JobChange, NewQueue};
use bw_core::ids::JobId;
use bw_core::locator::Locator;
use bw_core::ports::StorageErrorKind;
use bw_testkit::fakes::MemoryStorage;
use support::{Fixture, GatedProtocol, Setup, URL, folder};

fn locked() -> PathBuf {
    folder().join("locked")
}

async fn start() -> Fixture {
    let storage = MemoryStorage::default()
        .with_folder(folder())
        .with_read_only_folder(locked());
    let setup = Setup {
        storage: Arc::new(storage),
        ..Setup::default()
    };
    Fixture::start_with(setup, GatedProtocol::open()).await
}

/// A job waiting in a paused queue, so nothing of it is on disk.
async fn queued(fixture: &Fixture) -> JobId {
    let new = NewQueue {
        name: "Held".to_owned(),
        max_active: 1,
        directory: None,
        download_limit: None,
    };
    let held = fixture.engine.create_queue(new).await.expect("queue").id;
    fixture.engine.pause_queue(held).await.expect("pause");
    let add = AddJob {
        input: Locator::parse(URL).expect("URL"),
        directory: Some(folder().join("start")),
        queue: Some(held),
    };
    fixture.engine.add(add).await.expect("add").id
}

fn into(directory: PathBuf) -> JobChange {
    JobChange {
        directory: Some(directory),
        ..JobChange::default()
    }
}

#[tokio::test(start_paused = true)]
async fn a_job_with_nothing_on_disk_is_not_moved_to_a_folder_it_cannot_write() {
    let fixture = start().await;
    let id = queued(&fixture).await;

    let refused = fixture.engine.update_job(id, into(locked())).await;

    let Err(AppError::Storage(error)) = refused else {
        panic!("{refused:?}");
    };
    assert_eq!(error.kind, StorageErrorKind::PermissionDenied);
    let job = fixture.engine.job(id).await.expect("job");
    assert_eq!(job.directory, Some(folder().join("start")));
}

#[tokio::test(start_paused = true)]
async fn a_folder_not_made_yet_is_checked_by_the_nearest_one_above_it() {
    let fixture = start().await;
    let id = queued(&fixture).await;

    let refused = fixture.engine.update_job(id, into(locked().join("new"))).await;
    let moved = fixture
        .engine
        .update_job(id, into(folder().join("new").join("deeper")))
        .await;

    assert!(matches!(refused, Err(AppError::Storage(_))), "{refused:?}");
    let moved = moved.expect("a writable folder above takes the job");
    assert_eq!(moved.directory, Some(folder().join("new").join("deeper")));
}
