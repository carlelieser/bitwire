//! F-2.4: a queue's limit holds with no engine limit, and a job moved
//! from one limited queue to another takes the new queue's rate.

use crate::support::flowing::Flowing;
use crate::support::limited::{Limited, assert_rate, settings};
use bw_app::{NewQueue, Placement};
use bw_core::ids::QueueId;
use tokio::time::Instant;

const A: &str = "https://example.com/a.bin";

async fn queue(fixture: &Limited, name: &str, limit: u64) -> QueueId {
    let new = NewQueue {
        name: name.to_owned(),
        max_active: 4,
        directory: None,
        download_limit: Some(limit),
    };
    fixture.engine.create_queue(new).await.expect("create").id
}

#[tokio::test(start_paused = true)]
async fn a_queue_limit_holds_without_an_engine_limit() {
    let fixture = Limited::start(Flowing::default().serving(A, 960_000), settings(2)).await;
    let limited = queue(&fixture, "Limited", 32_000).await;

    let start = Instant::now();
    let id = fixture.add(A, Some(limited)).await;

    assert_rate(960_000, fixture.completed(id, A).await - start, 32_000);
}

#[tokio::test(start_paused = true)]
async fn a_job_moved_between_limited_queues_takes_the_new_queues_rate() {
    const BEFORE: u64 = 64_000;
    const LENGTH: u64 = BEFORE + 1_920_000;
    let fixture = Limited::start(Flowing::default().serving(A, LENGTH), settings(1)).await;
    let slow = queue(&fixture, "Slow", 16_000).await;
    let fast = queue(&fixture, "Fast", 64_000).await;
    fixture.protocol.hold_after(BEFORE);
    let start = Instant::now();
    let id = fixture.add(A, Some(slow)).await;

    fixture.stopped().await;
    assert_rate(BEFORE, Instant::now() - start, 16_000);
    fixture
        .engine
        .move_jobs(&[id], fast, Placement::Bottom)
        .await
        .expect("move");
    let moved = Instant::now();
    fixture.protocol.release();

    assert_rate(LENGTH - BEFORE, fixture.completed(id, A).await - moved, 64_000);
}
