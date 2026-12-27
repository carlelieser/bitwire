//! The `capture.recent` mark: the jobs a capture call added, newest first.

use std::sync::Arc;

use crate::support::{Fixture, GatedProtocol, Setup};
use bw_app::{AddJob, Batch, NewJob};
use bw_core::add_key::AddKey;
use bw_core::api::add::{AddStart, OnDuplicate};
use bw_core::api::capture::MAX_RECENT;
use bw_core::job::JobState;
use bw_core::locator::Locator;
use bw_core::ports::StatePort;
use bw_testkit::fakes::{MemoryState, PausedClock};

const KEY: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

fn capture_batch() -> Batch {
    Batch {
        on_duplicate: OnDuplicate::Add,
        start: AddStart::Paused,
        is_capture: true,
    }
}

fn new_job(url: &str) -> NewJob {
    NewJob::from(AddJob {
        input: Locator::parse(url).expect("a URL"),
        directory: None,
        queue: None,
    })
}

async fn capture_add(fixture: &Fixture, url: &str) -> String {
    let added = fixture
        .engine
        .add_batch(vec![new_job(url)], capture_batch())
        .await
        .expect("added");
    added.jobs.into_iter().next().expect("a job").id.to_string()
}

#[tokio::test(start_paused = true)]
async fn a_capture_add_lists_its_job_newest_first() {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    let first = capture_add(&fixture, "https://example.com/a.bin").await;
    let second = capture_add(&fixture, "https://example.com/b.bin").await;

    let listed = fixture.engine.recent_captured(5).await.expect("listed");

    assert_eq!(
        listed.iter().map(|job| job.id.as_str()).collect::<Vec<_>>(),
        [second.as_str(), first.as_str()]
    );
    assert_eq!(listed[0].name, "b.bin");
    assert_eq!(listed[0].state, JobState::Paused);
    assert_eq!(listed[0].completed_bytes, 0);
    assert_eq!(listed[0].total_bytes, None);
}

#[tokio::test(start_paused = true)]
async fn at_most_the_cap_jobs_are_listed_and_the_oldest_goes() {
    let state = Arc::new(MemoryState::default());
    let fixture = Fixture::start_on(Arc::clone(&state), GatedProtocol::open()).await;
    let urls: Vec<String> = (0..MAX_RECENT)
        .map(|n| format!("https://example.com/{n}.bin"))
        .collect();
    let jobs: Vec<NewJob> = urls.iter().map(String::as_str).map(new_job).collect();
    let oldest = fixture
        .engine
        .add_batch(vec![new_job("https://example.com/oldest.bin")], capture_batch())
        .await
        .expect("added")
        .jobs
        .into_iter()
        .next()
        .expect("a job")
        .id
        .to_string();
    fixture
        .engine
        .add_batch(jobs, capture_batch())
        .await
        .expect("added");

    let listed = fixture.engine.recent_captured(MAX_RECENT).await.expect("listed");

    assert_eq!(listed.len(), usize::try_from(MAX_RECENT).expect("a cap"));
    assert!(
        !listed.iter().any(|job| job.id == oldest),
        "the oldest was dropped"
    );
}

#[tokio::test(start_paused = true)]
async fn a_job_since_forgotten_is_left_out() {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    let kept = capture_add(&fixture, "https://example.com/a.bin").await;
    let gone = capture_add(&fixture, "https://example.com/b.bin").await;
    fixture
        .engine
        .forget(gone.parse().expect("a job id"))
        .await
        .expect("forgotten");

    let listed = fixture.engine.recent_captured(5).await.expect("listed");

    assert_eq!(
        listed.iter().map(|job| job.id.as_str()).collect::<Vec<_>>(),
        [kept.as_str()]
    );
}

#[tokio::test(start_paused = true)]
async fn an_add_that_added_nothing_lists_nothing_again() {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    let mut job = new_job("https://example.com/a.bin");
    job.key = AddKey::parse(KEY);
    let added = fixture
        .engine
        .add_batch(vec![job], capture_batch())
        .await
        .expect("added");
    let id = added.jobs.into_iter().next().expect("a job").id;
    let mut again = new_job("https://example.com/a.bin");
    again.key = AddKey::parse(KEY);
    let resent = fixture
        .engine
        .add_batch(vec![again], capture_batch())
        .await
        .expect("resent");
    assert_eq!(resent.jobs.len(), 0, "the same add added nothing");

    let listed = fixture.engine.recent_captured(5).await.expect("listed");

    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].id, id.to_string());
}

#[tokio::test(start_paused = true)]
async fn a_mark_the_store_cannot_read_counts_as_none_and_is_reported() {
    let state = Arc::new(MemoryState::default());
    let write = bw_core::ports::StateWrite::PutSetting {
        key: "capture.recent".to_owned(),
        value: "\"not a list\"".to_owned(),
    };
    state.commit(vec![write]).await.expect("store");
    let clock = Arc::new(PausedClock::with_wall_at(1_000));
    let setup = Setup {
        state: Arc::clone(&state),
        ..Setup::on_clock(Arc::clone(&clock))
    };
    let fixture = Fixture::start_with(setup, GatedProtocol::open()).await;
    let mut warnings = fixture.engine.warnings();

    let listed = fixture.engine.recent_captured(5).await.expect("listed");

    assert!(listed.is_empty());
    let warning = warnings.try_recv().expect("a warning");
    assert!(warning.starts_with("capture.recent "), "{warning}");
}
