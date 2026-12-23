//! F-2.4: downloads under the engine's and queues' limits hold the rate,
//! the tightest limit wins, and jobs and connections share a limit evenly.

use std::time::Duration;

use crate::support::flowing::Flowing;
use crate::support::limited::{Limited, assert_rate, settings};
use bw_app::NewQueue;
use bw_core::ids::QueueId;
use tokio::time::Instant;

const A: &str = "https://example.com/a.bin";
const B: &str = "https://example.com/b.bin";
const BLOCK: u64 = 64 * 1024;

async fn limited_queue(fixture: &Limited, limit: u64) -> QueueId {
    let new = NewQueue {
        name: "Limited".to_owned(),
        max_active: 4,
        directory: None,
        download_limit: Some(limit),
    };
    fixture.engine.create_queue(new).await.expect("create").id
}

#[tokio::test(start_paused = true)]
async fn a_download_holds_the_engine_limit_over_thirty_seconds() {
    for limit in [4_000, 64_000, 1_000_000] {
        let length = limit * 30;
        let fixture = Limited::start(Flowing::default().serving(A, length), settings(4)).await;
        fixture
            .engine
            .set_download_limit(Some(limit))
            .await
            .expect("limit");

        let start = Instant::now();
        let id = fixture.add(A, None).await;
        let done = fixture.completed(id, A).await;

        assert_rate(length, done - start, limit);
    }
}

#[tokio::test(start_paused = true)]
async fn a_download_holds_a_limit_of_1_gb_per_second_on_a_millisecond_timer() {
    const LIMIT: u64 = 1_000_000_000;
    let length = 64 * 1024 * 1024;
    let fixture = Limited::start(Flowing::default().serving(A, length), settings(4)).await;
    fixture
        .engine
        .set_download_limit(Some(LIMIT))
        .await
        .expect("limit");

    let start = Instant::now();
    let id = fixture.add(A, None).await;
    let done = fixture.completed(id, A).await;

    assert_rate(length, done - start, LIMIT);
}

#[tokio::test(start_paused = true)]
async fn a_queue_limit_under_the_engines_holds_and_the_rest_goes_to_other_jobs() {
    let protocol = Flowing::default().serving(A, 480_000).serving(B, 1_440_000);
    let fixture = Limited::start(protocol, settings(2)).await;
    fixture
        .engine
        .set_download_limit(Some(64_000))
        .await
        .expect("limit");
    let queue = limited_queue(&fixture, 16_000).await;

    let start = Instant::now();
    let slow = fixture.add(A, Some(queue)).await;
    let rest = fixture.add(B, None).await;

    // Each is timed when it completes, whichever completes first.
    let (slow_done, rest_done) = tokio::join!(fixture.completed(slow, A), fixture.completed(rest, B));
    assert_rate(480_000, slow_done - start, 16_000);
    assert_rate(1_440_000, rest_done - start, 48_000);
}

#[tokio::test(start_paused = true)]
async fn an_engine_limit_under_a_queues_holds() {
    let fixture = Limited::start(Flowing::default().serving(A, 960_000), settings(2)).await;
    fixture
        .engine
        .set_download_limit(Some(32_000))
        .await
        .expect("limit");
    let queue = limited_queue(&fixture, 1_000_000).await;

    let start = Instant::now();
    let id = fixture.add(A, Some(queue)).await;

    assert_rate(960_000, fixture.completed(id, A).await - start, 32_000);
}

#[tokio::test(start_paused = true)]
async fn jobs_share_a_limit_evenly_however_many_connections_each_runs() {
    let protocol = Flowing::default().serving(A, 960_000).serving_whole(B, 960_000);
    let fixture = Limited::start(protocol, settings(4)).await;
    fixture
        .engine
        .set_download_limit(Some(64_000))
        .await
        .expect("limit");

    let start = Instant::now();
    let many = fixture.add(A, None).await;
    let one = fixture.add(B, None).await;

    // Each is timed when it completes, whichever completes first.
    let (many_done, one_done) = tokio::join!(fixture.completed(many, A), fixture.completed(one, B));
    assert_rate(960_000, many_done - start, 32_000);
    assert_rate(960_000, one_done - start, 32_000);
    assert_eq!(
        fixture.protocol.opens(A).len(),
        4,
        "the first job ran 4 connections"
    );
    assert_eq!(fixture.protocol.opens(B).len(), 1, "the second job ran one");
}

#[tokio::test(start_paused = true)]
async fn a_jobs_connections_share_its_limit_evenly() {
    let fixture = Limited::start(Flowing::default().serving(A, 16 * BLOCK), settings(4)).await;
    fixture
        .engine
        .set_download_limit(Some(32_768))
        .await
        .expect("limit");

    let id = fixture.add(A, None).await;
    fixture.delivered(8 * BLOCK).await;
    let shown = fixture.engine.connections(id).await.expect("connections");
    let left: Vec<u64> = shown
        .connections
        .iter()
        .map(|connection| connection.remaining.end - connection.remaining.start)
        .collect();
    let spread = left.iter().max().expect("connections") - left.iter().min().expect("connections");
    assert!(
        spread <= 8_192,
        "halfway, each connection is within a piece of the others: {left:?}"
    );
    fixture.completed(id, A).await;

    let quarters: Vec<_> = (0..4)
        .map(|quarter| quarter * 4 * BLOCK..(quarter + 1) * 4 * BLOCK)
        .collect();
    assert_eq!(
        fixture.protocol.opens(A),
        quarters,
        "no connection ran ahead and took over another's range"
    );
}

#[tokio::test(start_paused = true)]
async fn the_speed_shown_is_the_limit() {
    let fixture = Limited::start(Flowing::default().serving(A, 1_920_000), settings(4)).await;
    fixture
        .engine
        .set_download_limit(Some(64_000))
        .await
        .expect("limit");
    let id = fixture.add(A, None).await;

    fixture.delivered(640_000).await;
    let shown = fixture.engine.connections(id).await.expect("connections");

    let total: u64 = shown
        .connections
        .iter()
        .map(|connection| connection.bytes_per_second)
        .sum();
    assert_rate(64_000, Duration::from_secs(1), total);
}

#[tokio::test(start_paused = true)]
async fn without_a_limit_on_its_queue_or_the_engine_a_download_is_not_paced() {
    let fixture = Limited::start(Flowing::default().serving(A, 16 * BLOCK), settings(4)).await;
    limited_queue(&fixture, 1_000).await;

    let start = Instant::now();
    let id = fixture.add(A, None).await;

    assert_eq!(fixture.completed(id, A).await, start, "nothing waited for time");
}
