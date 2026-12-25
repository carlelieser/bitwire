//! A folder whose path is not valid Unicode is refused wherever it enters,
//! with `folder_not_unicode` and the field it came in, since no text of it
//! names the same folder (#598). A system download folder that is not
//! valid Unicode leaves the engine with no download folder: it starts, and
//! an add with no folder of its own is refused, never put elsewhere.

#![cfg(unix)]

use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::path::PathBuf;

use crate::support::{Fixture, GatedProtocol, Setup, URL, folder, settings};
use bw_app::{AddJob, AppError, JobChange, NewQueue, Settings};
use bw_core::api::ErrorField;
use bw_core::locator::Locator;

fn unreadable() -> PathBuf {
    folder().join(OsStr::from_bytes(b"a\xff"))
}

fn add(directory: Option<PathBuf>) -> AddJob {
    AddJob {
        input: Locator::parse(URL).expect("fixture URL"),
        directory,
        queue: None,
    }
}

fn is_refused(result: &Result<impl std::fmt::Debug, AppError>, field: ErrorField) -> bool {
    matches!(result, Err(AppError::FolderNotUnicode(refused)) if *refused == field)
}

/// An engine whose built-in download folder is not valid Unicode.
async fn on_unreadable_default() -> Fixture {
    let setup = Setup {
        settings: Settings {
            default_dir: unreadable(),
            ..settings()
        },
        ..Setup::default()
    };
    Fixture::start_with(setup, GatedProtocol::open()).await
}

#[tokio::test(start_paused = true)]
async fn an_add_into_a_folder_that_is_not_unicode_is_refused_and_nothing_is_made() {
    let fixture = Fixture::start(GatedProtocol::open()).await;

    let refused = fixture.engine.add(add(Some(unreadable()))).await;

    assert!(is_refused(&refused, ErrorField::Directory), "{refused:?}");
    assert_eq!(fixture.engine.jobs().await.expect("jobs"), Vec::new());
    assert_eq!(fixture.storage.ops(), Vec::new(), "touched the disk");
}

#[tokio::test(start_paused = true)]
async fn a_queue_whose_folder_is_not_unicode_is_refused() {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    let new = NewQueue {
        name: "Nightly".to_owned(),
        max_active: 1,
        directory: Some(unreadable()),
        download_limit: None,
    };

    let refused = fixture.engine.create_queue(new).await;

    assert!(is_refused(&refused, ErrorField::Directory), "{refused:?}");
}

#[tokio::test(start_paused = true)]
async fn a_job_moved_to_a_folder_that_is_not_unicode_is_refused_and_stays() {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    let job = fixture.engine.add(add(Some(folder()))).await.expect("add");
    let change = JobChange {
        directory: Some(unreadable()),
        ..JobChange::default()
    };

    let refused = fixture.engine.update_job(job.id, change).await;

    assert!(is_refused(&refused, ErrorField::Directory), "{refused:?}");
    let kept = fixture.engine.job(job.id).await.expect("job");
    assert_eq!(kept.directory, Some(folder()));
}

#[tokio::test(start_paused = true)]
async fn a_system_download_folder_that_is_not_unicode_starts_with_no_download_folder() {
    let fixture = on_unreadable_default().await;

    let view = fixture.engine.settings();

    assert_eq!(view.storage.default_dir, "", "the view holds a lossy copy");
    assert!(view.default_dir_unusable);
}

#[tokio::test(start_paused = true)]
async fn an_add_with_no_folder_is_refused_when_the_system_download_folder_is_not_unicode() {
    let fixture = on_unreadable_default().await;

    let refused = fixture.engine.add(add(None)).await;

    assert!(is_refused(&refused, ErrorField::StorageDefaultDir), "{refused:?}");
    assert_eq!(fixture.engine.jobs().await.expect("jobs"), Vec::new());
}

#[tokio::test(start_paused = true)]
async fn an_add_with_its_own_folder_still_works_when_the_system_one_is_not_unicode() {
    let fixture = on_unreadable_default().await;

    let job = fixture.engine.add(add(Some(folder()))).await.expect("add");

    assert_eq!(job.directory, Some(folder()));
}

#[tokio::test(start_paused = true)]
async fn the_room_for_an_add_with_no_folder_is_refused_when_the_system_one_is_not_unicode() {
    let fixture = on_unreadable_default().await;

    let refused = fixture.engine.free_space(None, None).await;

    assert!(is_refused(&refused, ErrorField::StorageDefaultDir), "{refused:?}");
}

#[tokio::test(start_paused = true)]
async fn a_download_folder_that_is_valid_unicode_is_usable() {
    let fixture = Fixture::start(GatedProtocol::open()).await;

    let view = fixture.engine.settings();

    assert_eq!(view.storage.default_dir, folder().to_str().expect("text"));
    assert!(!view.default_dir_unusable);
}
