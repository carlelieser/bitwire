use crate::support::{BLOCK, Fixture, GatedProtocol, URL};
use bw_app::{AddJob, Added, AppError};
use bw_core::api::add::OnDuplicate;
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::ports::JobRecord;

const OTHER: &str = "https://example.com/files/other.bin";

fn download(url: &str) -> AddJob {
    AddJob {
        input: Locator::parse(url).expect("URL"),
        directory: None,
        queue: None,
    }
}

/// An engine with a job for `URL` that cannot finish.
async fn with_one_job() -> (Fixture, JobRecord) {
    let fixture = Fixture::start(GatedProtocol::gated_at(BLOCK)).await;
    let job = fixture.engine.add(download(URL)).await.expect("add");
    (fixture, job)
}

async fn add_both(fixture: &Fixture, on_duplicate: OnDuplicate) -> Result<Added, AppError> {
    let adds = vec![download(OTHER), download(URL)];
    fixture.engine.add_all(adds, on_duplicate).await
}

async fn inputs(fixture: &Fixture) -> Vec<String> {
    let jobs = fixture.engine.jobs().await.expect("jobs");
    jobs.iter().map(|job| job.input.to_string()).collect()
}

#[tokio::test(start_paused = true)]
async fn a_duplicate_is_refused_with_its_job_and_adds_nothing() {
    let (fixture, existing) = with_one_job().await;

    let refused = add_both(&fixture, OnDuplicate::Error).await;

    assert_eq!(refused, Err(AppError::Duplicate(existing.id)));
    assert_eq!(inputs(&fixture).await, [URL]);
}

#[tokio::test(start_paused = true)]
async fn skip_adds_the_rest_and_names_the_existing_job() {
    let (fixture, existing) = with_one_job().await;

    let added = add_both(&fixture, OnDuplicate::Skip).await.expect("add");

    let skipped: Vec<_> = added.skipped.iter().map(|job| job.id).collect();
    assert_eq!(skipped, [existing.id]);
    assert_eq!(added.jobs.len(), 1);
    assert_eq!(inputs(&fixture).await, [URL, OTHER]);
}

#[tokio::test(start_paused = true)]
async fn add_keeps_both() {
    let (fixture, _) = with_one_job().await;

    let added = add_both(&fixture, OnDuplicate::Add).await.expect("add");

    assert_eq!(added.jobs.len(), 2);
    assert_eq!(inputs(&fixture).await, [URL, OTHER, URL]);
}

#[tokio::test(start_paused = true)]
async fn replace_removes_the_old_job_and_downloads_again() {
    let (fixture, existing) = with_one_job().await;
    fixture
        .wait_for(existing.id, |job| job.completed_bytes >= BLOCK)
        .await;
    fixture.protocol.release();

    let added = add_both(&fixture, OnDuplicate::Replace).await.expect("add");

    assert_eq!(inputs(&fixture).await, [OTHER, URL]);
    assert_eq!(
        fixture.engine.job(existing.id).await,
        Err(AppError::UnknownJob(existing.id))
    );
    let replacement = &added.jobs[1];
    assert_ne!(replacement.id, existing.id);
    fixture.wait_for_state(replacement.id, State::Complete).await;
}

#[tokio::test(start_paused = true)]
async fn an_input_given_twice_in_one_call_counts_once() {
    let fixture = Fixture::start(GatedProtocol::gated_at(BLOCK)).await;
    let twice = || vec![download(URL), download(URL)];

    let once = fixture.engine.add_all(twice(), OnDuplicate::Error).await;
    assert_eq!(once.expect("add").jobs.len(), 1);

    let both = fixture.engine.add_all(twice(), OnDuplicate::Add).await;
    assert_eq!(both.expect("add").jobs.len(), 1);
}

#[tokio::test(start_paused = true)]
async fn add_again_on_both_rows_of_a_link_that_is_a_job_makes_one_more() {
    let (fixture, _) = with_one_job().await;
    let twice = vec![download(URL), download(URL)];

    let added = fixture
        .engine
        .add_all(twice, OnDuplicate::Add)
        .await
        .expect("add");

    assert_eq!(added.jobs.len(), 1);
    assert_eq!(inputs(&fixture).await, [URL, URL]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
async fn adds_at_the_same_time_cannot_miss_each_other() {
    let fixture = Fixture::start(GatedProtocol::gated_at(BLOCK)).await;
    for round in 0..20 {
        let url = format!("https://example.com/files/{round}.bin");
        let adds: Vec<_> = (0..8)
            .map(|_| {
                let (engine, add) = (fixture.engine.clone(), vec![download(&url)]);
                tokio::spawn(async move { engine.add_all(add, OnDuplicate::Error).await.is_ok() })
            })
            .collect();
        let mut accepted = 0;
        for add in adds {
            accepted += usize::from(add.await.expect("add ran"));
        }
        assert_eq!(accepted, 1);
    }
}
