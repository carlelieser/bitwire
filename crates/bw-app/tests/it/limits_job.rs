//! F-2.4: a job's own limit is a level under its queue's: the tighter of
//! the two holds, a change applies to the running download at once, and
//! the job keeps its limit when it moves.

mod support;

use bw_app::{AddJob, AppError, JobChange, NewJob, NewQueue, Placement, QueueChange};
use bw_core::ids::{JobId, QueueId};
use bw_core::limit_rules::{LimitField, LimitRefusal, LimitRule};
use bw_core::locator::Locator;
use support::flowing::Flowing;
use support::limited::{Limited, assert_rate, settings};
use tokio::time::Instant;

const A: &str = "https://example.com/a.bin";
const B: &str = "https://example.com/b.bin";

async fn limited_queue(fixture: &Limited, limit: u64) -> QueueId {
    let new = NewQueue {
        name: "Limited".to_owned(),
        max_active: 4,
        directory: None,
        download_limit: Some(limit),
    };
    fixture.engine.create_queue(new).await.expect("create").id
}

/// Adds `url` to `queue` with its own `limit`.
async fn add(fixture: &Limited, url: &str, queue: Option<QueueId>, limit: Option<u64>) -> JobId {
    let job = AddJob {
        input: Locator::parse(url).expect("fixture URL"),
        directory: None,
        queue,
    };
    let new = NewJob {
        download_limit: limit,
        ..NewJob::from(job)
    };
    fixture.engine.add(new).await.expect("add").id
}

async fn set_limit(fixture: &Limited, id: JobId, limit: Option<u64>) -> Instant {
    let change = JobChange {
        download_limit: Some(limit),
        ..JobChange::default()
    };
    fixture.engine.update_job(id, change).await.expect("update");
    Instant::now()
}

#[tokio::test(start_paused = true)]
async fn a_job_limit_under_its_queues_holds_over_its_connections() {
    let fixture = Limited::start(Flowing::default().serving(A, 480_000), settings(4)).await;
    let queue = limited_queue(&fixture, 64_000).await;

    let start = Instant::now();
    let id = add(&fixture, A, Some(queue), Some(16_000)).await;

    assert_rate(480_000, fixture.completed(id, A).await - start, 16_000);
    assert_eq!(fixture.protocol.opens(A).len(), 4, "it ran 4 connections");
}

#[tokio::test(start_paused = true)]
async fn a_queue_limit_under_a_jobs_holds_and_the_jobs_holds_once_it_is_lifted() {
    const HELD: u64 = 480_000;
    const LENGTH: u64 = HELD + 30 * 64_000;
    let fixture = Limited::start(Flowing::default().serving(A, LENGTH), settings(2)).await;
    let queue = limited_queue(&fixture, 16_000).await;
    fixture.protocol.hold_after(HELD);

    let start = Instant::now();
    let id = add(&fixture, A, Some(queue), Some(64_000)).await;

    fixture.streams_stopped(2).await;
    assert_rate(HELD, Instant::now() - start, 16_000);
    let lifted = QueueChange {
        download_limit: Some(None),
        ..QueueChange::default()
    };
    fixture.engine.update_queue(queue, lifted).await.expect("lift");
    let lifted = Instant::now();
    fixture.protocol.release();
    assert_rate(LENGTH - HELD, fixture.completed(id, A).await - lifted, 64_000);
}

#[tokio::test(start_paused = true)]
async fn two_jobs_under_a_queue_limit_each_hold_their_own() {
    let protocol = Flowing::default().serving(A, 480_000).serving(B, 960_000);
    let fixture = Limited::start(protocol, settings(2)).await;
    let queue = limited_queue(&fixture, 64_000).await;

    let start = Instant::now();
    let slow = add(&fixture, A, Some(queue), Some(16_000)).await;
    let quicker = add(&fixture, B, Some(queue), Some(32_000)).await;

    // Each is timed when it completes, whichever completes first.
    let (slow_done, quicker_done) = tokio::join!(fixture.completed(slow, A), fixture.completed(quicker, B));
    assert_rate(480_000, slow_done - start, 16_000);
    assert_rate(960_000, quicker_done - start, 32_000);
}

#[tokio::test(start_paused = true)]
async fn a_job_limit_changed_mid_download_holds_from_the_change_on() {
    for (before, after) in [(64_000, 16_000), (16_000, 64_000)] {
        let held = before;
        let length = held + 30 * after;
        let fixture = Limited::start(Flowing::default().serving(A, length), settings(1)).await;
        fixture.protocol.hold_after(held);
        let start = Instant::now();
        let id = add(&fixture, A, None, Some(before)).await;

        fixture.stopped().await;
        assert_rate(held, Instant::now() - start, before);
        let changed = set_limit(&fixture, id, Some(after)).await;
        fixture.protocol.release();

        assert_rate(length - held, fixture.completed(id, A).await - changed, after);
    }
}

#[tokio::test(start_paused = true)]
async fn a_job_limit_raised_while_a_piece_waits_holds_from_that_instant() {
    const RAISED: u64 = 10_000_000;
    let fixture = Limited::start(Flowing::default().serving(A, RAISED), settings(1)).await;
    let id = add(&fixture, A, None, Some(1_000)).await;

    // The job's bucket starts with no credit, so the first piece of the
    // first chunk waits a quarter second at 1 KB/s from the instant the
    // chunk arrives. Unless the raise wakes it, the bytes the new rate
    // earns meanwhile are lost to the bucket's idle cap.
    fixture.delivered(1).await;
    let raised = set_limit(&fixture, id, Some(RAISED)).await;

    assert_rate(RAISED, fixture.completed(id, A).await - raised, RAISED);
}

#[tokio::test(start_paused = true)]
async fn a_cleared_job_limit_frees_the_download_at_once() {
    let fixture = Limited::start(Flowing::default().serving(A, 960_000), settings(2)).await;
    let id = add(&fixture, A, None, Some(1_000)).await;

    fixture.delivered(8_000).await;
    let cleared = set_limit(&fixture, id, None).await;

    assert_eq!(fixture.completed(id, A).await, cleared, "nothing waited after");
    let job = fixture.engine.job(id).await.expect("job");
    assert_eq!(job.download_limit, None);
}

#[tokio::test(start_paused = true)]
async fn a_job_limit_cleared_while_it_probes_is_gone_when_it_starts() {
    let fixture = Limited::start(Flowing::default().serving(A, 960_000), settings(2)).await;
    fixture.protocol.hold_probes();
    let start = Instant::now();
    let id = add(&fixture, A, None, Some(1_000)).await;

    fixture.protocol.probe_held().await;
    set_limit(&fixture, id, None).await;
    fixture.protocol.release_probes();

    assert_eq!(
        fixture.completed(id, A).await,
        start,
        "nothing waited for the old limit"
    );
}

#[tokio::test(start_paused = true)]
async fn a_moved_job_keeps_its_own_limit() {
    const BEFORE: u64 = 16_000;
    const LENGTH: u64 = BEFORE + 480_000;
    let fixture = Limited::start(Flowing::default().serving(A, LENGTH), settings(1)).await;
    let queue = limited_queue(&fixture, 1_000_000).await;
    fixture.protocol.hold_after(BEFORE);
    let id = add(&fixture, A, Some(queue), Some(16_000)).await;

    fixture.stopped().await;
    let default = fixture.engine.default_queue();
    fixture
        .engine
        .move_jobs(&[id], default, Placement::Bottom)
        .await
        .expect("move");
    let moved = Instant::now();
    fixture.protocol.release();

    assert_rate(LENGTH - BEFORE, fixture.completed(id, A).await - moved, 16_000);
}

#[tokio::test(start_paused = true)]
async fn a_job_limit_out_of_range_is_refused_as_a_queues_is() {
    let fixture = Limited::start(Flowing::default().serving(A, 1_000), settings(1)).await;
    let out_of_range = || LimitRefusal {
        field: LimitField::DownloadLimit,
        rule: LimitRule::out_of_range(),
    };
    let job = AddJob {
        input: Locator::parse(A).expect("fixture URL"),
        directory: None,
        queue: None,
    };
    let refused = NewJob {
        download_limit: Some(999),
        ..NewJob::from(job.clone())
    };
    let added = fixture.engine.add(refused).await;
    assert!(matches!(added, Err(AppError::Limit(refusal)) if refusal == out_of_range()));

    let id = fixture.engine.add(job).await.expect("add").id;
    let change = JobChange {
        download_limit: Some(Some(100_000_000_001)),
        ..JobChange::default()
    };
    let updated = fixture.engine.update_job(id, change).await;
    assert!(matches!(updated, Err(AppError::Limit(refusal)) if refusal == out_of_range()));
}
