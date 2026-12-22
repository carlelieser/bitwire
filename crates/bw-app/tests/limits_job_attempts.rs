//! F-2.4: a job's own limit is kept with the job, so each new attempt
//! runs under it: after a pause, after a retry, and after the engine
//! starts again.

mod support;

use bw_app::{AddJob, NewJob};
use bw_core::ids::JobId;
use bw_core::job::{JobErrorKind, State};
use bw_core::locator::Locator;
use bw_core::ports::{AdapterFailure, Retry};
use support::flowing::Flowing;
use support::limited::{Limited, assert_rate, settings};
use tokio::time::Instant;

const A: &str = "https://example.com/a.bin";
const LIMIT: u64 = 16_000;
const HELD: u64 = 16_000;
const LENGTH: u64 = HELD + 30 * LIMIT;

async fn add(fixture: &Limited) -> JobId {
    let job = AddJob {
        input: Locator::parse(A).expect("fixture URL"),
        directory: None,
        queue: None,
    };
    let new = NewJob {
        download_limit: Some(LIMIT),
        ..NewJob::from(job)
    };
    fixture.engine.add(new).await.expect("add").id
}

/// A job under its own limit that has passed all the server let out.
async fn held(protocol: Flowing) -> (Limited, JobId) {
    let fixture = Limited::start(protocol, settings(1)).await;
    fixture.protocol.hold_after(HELD);
    let id = add(&fixture).await;
    fixture.stopped().await;
    (fixture, id)
}

/// When a new attempt was started, and how many ranges were opened before.
struct Started {
    at: Instant,
    opened: usize,
}

fn started(fixture: &Limited) -> Started {
    let opened = fixture.protocol.opens(A).len();
    Started {
        at: Instant::now(),
        opened,
    }
}

/// Lets the server go on and checks that what the new attempt asked for
/// passes at the job's limit from its start.
async fn rest_holds_the_limit(fixture: &Limited, id: JobId, attempt: Started) {
    fixture.protocol.release();
    let done = fixture.completed(id, A).await;
    let asked = fixture.protocol.opens(A)[attempt.opened..]
        .iter()
        .map(|range| range.end - range.start)
        .sum::<u64>();
    assert!(asked > 0, "the new attempt asked for the rest");
    assert_rate(asked, done - attempt.at, LIMIT);
}

#[tokio::test(start_paused = true)]
async fn a_resumed_job_runs_under_its_limit() {
    let (fixture, id) = held(Flowing::default().serving(A, LENGTH)).await;

    fixture.engine.pause(id).await.expect("pause");
    fixture
        .until(id, |job| matches!(job.state, State::Paused { .. }))
        .await;
    let resumed = started(&fixture);
    fixture.engine.resume(id).await.expect("resume");

    rest_holds_the_limit(&fixture, id, resumed).await;
}

#[tokio::test(start_paused = true)]
async fn a_retried_job_runs_under_its_limit() {
    let refused = AdapterFailure::new(JobErrorKind::HttpStatus, Retry::Fatal, "the range was refused");
    let protocol = Flowing::default().serving(A, LENGTH).failing_after(HELD, refused);
    let fixture = Limited::start(protocol, settings(1)).await;
    let id = add(&fixture).await;
    fixture.until(id, |job| job.state.is_terminal()).await;

    let retried = started(&fixture);
    fixture.engine.retry(id, false).await.expect("retry");

    rest_holds_the_limit(&fixture, id, retried).await;
}

#[tokio::test(start_paused = true)]
async fn a_job_runs_under_its_limit_once_the_engine_starts_again() {
    let (fixture, id) = held(Flowing::default().serving(A, LENGTH)).await;

    let restart = started(&fixture);
    let fixture = fixture.restarted(settings(1)).await;
    fixture.until(id, |job| job.state == State::Active).await;

    rest_holds_the_limit(&fixture, id, restart).await;
}
