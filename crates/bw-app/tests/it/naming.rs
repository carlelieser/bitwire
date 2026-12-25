use std::path::PathBuf;
use std::sync::Arc;

use crate::support::served::{self, Served};
use crate::support::{BLOCK, Fixture, GatedProtocol, Setup, URL, body, folder, idle, within};
use bw_app::{AddJob, AppError, NewJob};
use bw_core::api::add::OnDuplicate;
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::path::TargetPath;
use bw_core::ports::{JobRecord, StoragePort};
use bw_testkit::fakes::MemoryStorage;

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
    let adds = (0..count)
        .map(|row| download_to(&format!("{URL}?row={row}"), None))
        .collect();
    let added = fixture.engine.add_all(adds, OnDuplicate::Add).await.expect("add");
    added.jobs
}

fn names(jobs: &[JobRecord]) -> Vec<&str> {
    jobs.iter().map(|job| job.name.as_str()).collect()
}

#[tokio::test(start_paused = true)]
async fn a_second_and_third_job_with_one_name_are_numbered() {
    let fixture = holding().await;

    let jobs = [add(&fixture).await, add(&fixture).await, add(&fixture).await];

    assert_eq!(names(&jobs), THREE);
}

#[tokio::test(start_paused = true)]
async fn jobs_added_together_are_numbered_against_each_other() {
    let fixture = holding().await;

    let jobs = add_together(&fixture, 3).await;

    assert_eq!(names(&jobs), THREE);
}

#[tokio::test(start_paused = true)]
async fn a_finished_file_takes_its_name_from_a_new_job() {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    let done = add(&fixture).await;
    fixture.wait_for_state(done.id, State::Complete).await;

    let next = add(&fixture).await;

    assert_eq!(next.name, "file (1).bin");
}

#[tokio::test(start_paused = true)]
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

#[tokio::test(start_paused = true)]
async fn the_same_name_in_another_folder_is_not_taken() {
    let fixture = holding().await;
    add(&fixture).await;

    let elsewhere = download_to(URL, Some(folder().join("elsewhere")));
    let other = fixture.engine.add(elsewhere).await.expect("add");

    assert_eq!(other.name, "file.bin");
}

#[tokio::test(start_paused = true)]
async fn a_numbered_name_stays_within_the_byte_limit() {
    let fixture = holding().await;
    let long = format!("https://example.com/files/{}.bin", "x".repeat(251));
    fixture.engine.add(download_to(&long, None)).await.expect("add");

    let numbered = fixture.engine.add(download_to(&long, None)).await.expect("add");

    assert_eq!(numbered.name.len(), 255);
    assert!(numbered.name.ends_with(" (1).bin"), "{}", numbered.name);
}

#[tokio::test(start_paused = true)]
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

fn url_of(name: &str) -> String {
    format!("https://example.com/files/{name}")
}

/// Adds one job per URL together; each runs until the gate opens.
async fn add_running(fixture: &Fixture, urls: &[String]) -> Vec<JobRecord> {
    let adds = urls.iter().map(|url| download_to(url, None)).collect();
    let added = fixture.engine.add_all(adds, OnDuplicate::Add).await.expect("add");
    let mut running = Vec::new();
    for job in &added.jobs {
        running.push(fixture.wait_for(job.id, |job| job.completed_bytes >= BLOCK).await);
    }
    running
}

async fn complete_all(fixture: &Fixture, jobs: &[JobRecord]) {
    fixture.protocol.release();
    for job in jobs {
        fixture.wait_for_state(job.id, State::Complete).await;
    }
}

fn sorted_names(jobs: &[JobRecord]) -> Vec<String> {
    let mut names: Vec<String> = jobs.iter().map(|job| job.name.clone()).collect();
    names.sort();
    names
}

#[tokio::test(start_paused = true)]
async fn jobs_the_server_gives_one_name_are_numbered_and_keep_their_bytes() {
    let fixture = Fixture::start(GatedProtocol::gated_at(2 * BLOCK)).await;

    let jobs = add_running(&fixture, &[url_of("a.bin"), url_of("b.bin")]).await;

    assert_eq!(sorted_names(&jobs), ["file (1).bin", "file.bin"]);
    complete_all(&fixture, &jobs).await;
    for name in ["file.bin", "file (1).bin"] {
        let file = fixture.storage.file(&folder().join(name));
        assert_eq!(file.as_deref(), Some(&body()[..]), "{name}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_name_the_server_suggests_is_numbered_when_a_finished_file_has_it() {
    let fixture = Fixture::start(GatedProtocol::gated_at(2 * BLOCK)).await;
    fixture.protocol.suggest(&url_of("a.bin"), "taken.bin");
    fixture.protocol.suggest(&url_of("b.bin"), "taken.bin");
    let first = add_running(&fixture, &[url_of("a.bin")]).await;
    complete_all(&fixture, &first).await;
    fixture.protocol.hold();

    let second = add_running(&fixture, &[url_of("b.bin")]).await;

    assert_eq!(names(&second), ["taken (1).bin"]);
    complete_all(&fixture, &second).await;
}

#[tokio::test(start_paused = true)]
async fn a_resumed_job_keeps_the_name_it_has() {
    let fixture = Fixture::start(GatedProtocol::gated_at(2 * BLOCK)).await;
    let url = url_of("a.bin");
    fixture.protocol.suggest(&url, "first.bin");
    let job = fixture.engine.add(download_to(&url, None)).await.expect("add");
    fixture
        .wait_for(job.id, |job| {
            job.name == "first.bin" && job.completed_bytes >= BLOCK
        })
        .await;
    fixture.engine.pause(job.id).await.expect("pause");
    fixture.protocol.suggest(&url, "second.bin");

    fixture.engine.resume(job.id).await.expect("resume");
    fixture.protocol.release();

    let done = fixture.wait_for_state(job.id, State::Complete).await;
    assert_eq!(done.name, "first.bin");
}

/// An engine whose first check for `file.bin` waits for a second one, so
/// two picks of that name that are not serialized overlap every time.
/// Serialized picks never bring the second: [`release_when_idle`] ends the
/// wait.
async fn meeting_at_file_bin() -> Fixture {
    let meeting = MemoryStorage::default()
        .with_folder(folder())
        .with_exists_rendezvous(folder().join("file.bin"));
    let setup = Setup {
        storage: Arc::new(meeting),
        ..Setup::default()
    };
    Fixture::start_with(setup, GatedProtocol::gated_at(2 * BLOCK)).await
}

/// Lets the held check go once every task waits, so no second check is coming.
async fn release_when_idle(fixture: &Fixture) {
    fixture.storage.rendezvous_held().await;
    idle().await;
    fixture.storage.release_rendezvous();
}

#[tokio::test(start_paused = true)]
async fn jobs_planned_together_never_pick_one_name() {
    let fixture = meeting_at_file_bin().await;

    let urls = [url_of("a.bin"), url_of("b.bin")];
    let adding = add_running(&fixture, &urls);
    let both = async { tokio::join!(adding, release_when_idle(&fixture)) };
    let (jobs, ()) = within(both).await.expect("the adds end");

    assert_eq!(sorted_names(&jobs), ["file (1).bin", "file.bin"]);
}

#[tokio::test(start_paused = true)]
async fn an_add_during_a_plan_does_not_pick_the_planned_name() {
    let fixture = meeting_at_file_bin().await;
    fixture
        .engine
        .add(download_to(&url_of("a.bin"), None))
        .await
        .expect("add");
    fixture
        .until("the plan to check file.bin", || {
            fixture.storage.rendezvous_arrivals() >= 1
        })
        .await;

    let adding = fixture.engine.add(download_to(&url_of("file.bin"), None));
    let both = async { tokio::join!(adding, release_when_idle(&fixture)) };
    let (added, ()) = within(both).await.expect("the add ends");

    assert_eq!(added.expect("add").name, "file (1).bin");
}

#[tokio::test(start_paused = true)]
async fn a_name_given_at_add_outlasts_the_one_the_server_suggests() {
    let protocol = Arc::new(Served {
        suggested_name: Some("suggested.bin".to_owned()),
        ..Served::new(body(), Vec::new())
    });
    let fixture = served::Fixture::start(served::Setup::new(protocol)).await;
    let new = NewJob {
        name: Some("chosen.bin".to_owned()),
        ..download_to(URL, None).into()
    };

    let id = fixture.engine.add(new).await.expect("add").id;
    let done = fixture.settled(id).await;

    assert_eq!(done.name, "chosen.bin");
    let placed = fixture.storage.file(&folder().join("chosen.bin"));
    assert_eq!(placed.as_deref(), Some(&body()[..]));
}

#[tokio::test(start_paused = true)]
async fn a_name_given_at_add_is_refused_when_it_cannot_be_a_file_name() {
    let fixture = holding().await;
    let new = NewJob {
        name: Some("nested/file.bin".to_owned()),
        ..download_to(URL, None).into()
    };

    let refused = fixture.engine.add(new).await;

    assert!(matches!(refused, Err(AppError::InvalidInput(_))), "{refused:?}");
}
