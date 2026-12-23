//! The engine refuses a link or folder longer than a job's may be on
//! every route that sets one, before anything is stored, whatever the
//! caller checked (ARCHITECTURE §9.2).

use std::path::PathBuf;

use crate::support::{Fixture, GatedProtocol, URL, folder};
use bw_app::{AddJob, AppError, JobChange, NewQueue, QueueChange};
use bw_core::locator::Locator;
use bw_core::text_bounds::{JobText, MAX_DIRECTORY_BYTES, MAX_INPUT_BYTES};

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
