//! The engine refuses a link or folder longer than a job's may be on
//! every route that sets one, before anything is stored, whatever the
//! caller checked (ARCHITECTURE §9.2).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::support::{Fixture, GatedProtocol, Setup, URL, folder, settings};
use bw_app::{AddJob, AppError, JobChange, NewQueue, QueueChange, Settings};
use bw_core::category::FolderKept;
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::text_bounds::{JobText, MAX_DIRECTORY_BYTES, MAX_INPUT_BYTES};
use bw_testkit::fakes::MemoryStorage;

fn long_link() -> Locator {
    let base = "https://example.com/file.bin?sig=";
    Locator::parse(&format!("{base}{}", "s".repeat(MAX_INPUT_BYTES + 1 - base.len()))).expect("a URL")
}

fn long_folder() -> PathBuf {
    let root = folder();
    let len = MAX_DIRECTORY_BYTES + 1 - root.as_os_str().len() - 1;
    root.join("d".repeat(len))
}

fn add(input: Locator, directory: Option<PathBuf>) -> AddJob {
    AddJob {
        input,
        directory,
        queue: None,
    }
}

fn assert_too_long(refused: Result<impl std::fmt::Debug, AppError>, text: JobText) {
    match refused.expect_err("refused") {
        AppError::TooLong(refusal) => assert_eq!(refusal.text, text),
        other => panic!("not refused for its length: {other:?}"),
    }
}

#[tokio::test(start_paused = true)]
async fn an_add_with_a_link_or_folder_past_its_bound_is_refused_and_stores_nothing() {
    let fixture = Fixture::start_with(Default::default(), GatedProtocol::open()).await;

    let link = fixture.engine.add(add(long_link(), None)).await;
    let folder = fixture
        .engine
        .add(add(Locator::parse(URL).expect("a URL"), Some(long_folder())))
        .await;

    assert_too_long(link, JobText::Input);
    assert_too_long(folder, JobText::Directory);
    assert!(fixture.engine.jobs().await.expect("jobs").is_empty());
}

#[tokio::test(start_paused = true)]
async fn a_change_to_a_link_or_folder_past_its_bound_is_refused_and_changes_nothing() {
    let fixture = Fixture::start_with(Default::default(), GatedProtocol::open()).await;
    let job = fixture
        .engine
        .add(add(Locator::parse(URL).expect("a URL"), None))
        .await
        .expect("added");
    let moved = JobChange {
        directory: Some(long_folder()),
        ..JobChange::default()
    };
    let new = NewQueue {
        name: "Long".to_owned(),
        max_active: 1,
        directory: Some(long_folder()),
        download_limit: None,
    };
    let changed = QueueChange {
        directory: Some(Some(long_folder())),
        ..QueueChange::default()
    };

    assert_too_long(
        fixture.engine.refresh_source(job.id, long_link()).await,
        JobText::Input,
    );
    assert_too_long(fixture.engine.update_job(job.id, moved).await, JobText::Directory);
    assert_too_long(fixture.engine.create_queue(new).await, JobText::Directory);
    let default = fixture.engine.default_queue();
    assert_too_long(
        fixture.engine.update_queue(default, changed).await,
        JobText::Directory,
    );
    let jobs = fixture.engine.jobs().await.expect("jobs");
    assert_eq!(jobs[0].input, job.input);
    assert_eq!(jobs[0].directory, job.directory);
}

/// A download folder whose `Video` folder is within a folder's bound and
/// whose `Documents` one is past it.
fn download_folder() -> PathBuf {
    let root = folder();
    let len = MAX_DIRECTORY_BYTES - "/Video".len() - root.as_os_str().len() - 1;
    root.join("d".repeat(len))
}

const FILM: &str = "https://example.com/films/film.mkv";

async fn sorting_into(downloads: &Path, protocol: GatedProtocol) -> Fixture {
    let setup = Setup {
        settings: Settings {
            sort_by_category: true,
            default_dir: downloads.to_path_buf(),
            ..settings()
        },
        storage: Arc::new(
            MemoryStorage::default()
                .with_folder(downloads.join("Video"))
                .with_folder(folder().join("elsewhere")),
        ),
        ..Setup::default()
    };
    Fixture::start_with(setup, protocol).await
}

#[tokio::test(start_paused = true)]
async fn a_job_whose_probe_names_a_category_too_long_to_sort_into_keeps_its_folder_and_says_why() {
    let downloads = download_folder();
    let fixture = sorting_into(&downloads, GatedProtocol::open()).await;
    fixture.protocol.suggest(FILM, "report.pdf");

    let job = fixture
        .engine
        .add(add(Locator::parse(FILM).expect("a URL"), None))
        .await
        .expect("added");
    let done = fixture.wait_for_state(job.id, State::Complete).await;

    assert_eq!(done.category, "documents");
    assert_eq!(done.directory, Some(downloads.join("Video")));
    assert_eq!(done.folder_kept, Some(FolderKept::too_long("documents")));
}

fn change(category: Option<&str>, directory: Option<PathBuf>) -> JobChange {
    JobChange {
        category: category.map(|id| Some(id.to_owned())),
        directory,
        ..JobChange::default()
    }
}

#[tokio::test(start_paused = true)]
async fn a_kept_folder_is_forgotten_once_sorting_places_the_job_or_a_folder_is_set() {
    let downloads = download_folder();
    let fixture = sorting_into(&downloads, GatedProtocol::open()).await;
    let held = NewQueue {
        name: "Held".to_owned(),
        max_active: 1,
        directory: None,
        download_limit: None,
    };
    let queue = fixture.engine.create_queue(held).await.expect("queue").id;
    fixture.engine.pause_queue(queue).await.expect("paused");
    let added = AddJob {
        queue: Some(queue),
        ..add(Locator::parse(FILM).expect("a URL"), None)
    };
    let id = fixture.engine.add(added).await.expect("added").id;
    let update = async |change| fixture.engine.update_job(id, change).await.expect("updated");

    let kept = update(change(Some("documents"), None)).await;
    let placed = update(change(Some("video"), None)).await;
    update(change(Some("documents"), None)).await;
    let set = update(change(None, Some(folder().join("elsewhere")))).await;

    assert_eq!(kept.directory, Some(downloads.join("Video")));
    assert_eq!(kept.folder_kept, Some(FolderKept::too_long("documents")));
    assert_eq!(placed.folder_kept, None);
    assert_eq!(set.folder_kept, None);
}
