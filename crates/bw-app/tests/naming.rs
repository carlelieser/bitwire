mod support;

use std::path::PathBuf;

use bw_app::AddJob;
use bw_core::api::add::OnDuplicate;
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::path::TargetPath;
use bw_core::ports::{JobRecord, StoragePort};
use support::{BLOCK, Fixture, GatedProtocol, URL, folder};

const THREE: [&str; 3] = ["file.bin", "file (1).bin", "file (2).bin"];

fn download_to(url: &str, directory: Option<PathBuf>) -> AddJob {
    AddJob {
        input: Locator::parse(url).expect("URL"),
        directory,
        queue: None,
    }
}

async fn add(fixture: &Fixture) -> JobRecord {
    fixture.engine.add(download_to(URL, None)).await.expect("add")
}

/// An engine whose jobs stay unfinished.
async fn holding() -> Fixture {
    Fixture::start(GatedProtocol::gated_at(BLOCK)).await
}

async fn add_together(fixture: &Fixture, count: usize) -> Vec<JobRecord> {
    let adds = (0..count).map(|_| download_to(URL, None)).collect();
    let added = fixture.engine.add_all(adds, OnDuplicate::Add).await.expect("add");
    added.jobs
}

fn names(jobs: &[JobRecord]) -> Vec<&str> {
    jobs.iter().map(|job| job.name.as_str()).collect()
}

#[tokio::test]
async fn a_second_and_third_job_with_one_name_are_numbered() {
    let fixture = holding().await;

    let jobs = [add(&fixture).await, add(&fixture).await, add(&fixture).await];

    assert_eq!(names(&jobs), THREE);
}

#[tokio::test]
async fn jobs_added_together_are_numbered_against_each_other() {
    let fixture = holding().await;

    let jobs = add_together(&fixture, 3).await;

    assert_eq!(names(&jobs), THREE);
}

#[tokio::test]
async fn a_finished_file_takes_its_name_from_a_new_job() {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    let done = add(&fixture).await;
    fixture.wait_for_state(done.id, State::Complete).await;

    let next = add(&fixture).await;

    assert_eq!(next.name, "file (1).bin");
}

#[tokio::test]
async fn a_completed_job_whose_file_is_gone_leaves_its_name_free() {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    let done = add(&fixture).await;
    fixture.wait_for_state(done.id, State::Complete).await;
    let file = TargetPath::new(folder().join("file.bin")).expect("absolute");
    let storage: &dyn StoragePort = &*fixture.storage;
    storage.trash(&file).await.expect("trash");

    let next = add(&fixture).await;

    assert_eq!(next.name, "file.bin");
}

#[tokio::test]
async fn the_same_name_in_another_folder_is_not_taken() {
    let fixture = holding().await;
    add(&fixture).await;

    let elsewhere = download_to(URL, Some(folder().join("elsewhere")));
    let other = fixture.engine.add(elsewhere).await.expect("add");

    assert_eq!(other.name, "file.bin");
}

#[tokio::test]
async fn a_numbered_name_stays_within_the_byte_limit() {
    let fixture = holding().await;
    let long = format!("https://example.com/files/{}.bin", "x".repeat(251));
    fixture.engine.add(download_to(&long, None)).await.expect("add");

    let numbered = fixture.engine.add(download_to(&long, None)).await.expect("add");

    assert_eq!(numbered.name.len(), 255);
    assert!(numbered.name.ends_with(" (1).bin"), "{}", numbered.name);
}

#[tokio::test]
async fn numbered_jobs_each_complete_with_their_own_file() {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    let jobs = add_together(&fixture, 3).await;
    let mut finished = Vec::new();
    for job in &jobs {
        finished.push(fixture.wait_for_state(job.id, State::Complete).await);
    }

    assert_eq!(names(&finished), THREE);
    for name in THREE {
        let file = fixture.storage.file(&folder().join(name));
        assert!(file.is_some(), "{name} was not written");
    }
}
