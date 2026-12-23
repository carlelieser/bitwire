//! ARCHITECTURE §7.4: under a limit a job runs no more connections than
//! its share keeps receiving, its own limit included, and gets its count
//! back once the limit ends.

use std::time::Duration;

use crate::support::flowing::Flowing;
use crate::support::limited::{Limited, settings};
use bw_app::{AddJob, ConnectionStatus, JobChange, NewJob, NewQueue, Settings};
use bw_core::locator::Locator;

const BLOCK: u64 = 64 * 1024;
/// What [`Flowing`] sends at a time.
const CHUNK: u64 = 4 * 1024;

#[tokio::test(start_paused = true)]
async fn eight_jobs_at_the_lowest_limit_run_two_connections_each_and_none_stalls() {
    let urls: Vec<String> = (0..8)
        .map(|index| format!("https://example.com/{index}.bin"))
        .collect();
    let protocol = urls.iter().fold(Flowing::default(), |protocol, url| {
        protocol.serving(url, 8 * BLOCK)
    });
    // Room on the host for every job's probe besides two jobs' eight
    // connections: a job joins the limit's shares only once it probed.
    let roomy = Settings {
        connections_per_host: 64,
        connections_global: 128,
        ..settings(8)
    };
    let fixture = Limited::start(protocol, roomy).await;
    fixture
        .engine
        .set_download_limit(Some(1_000))
        .await
        .expect("limit");
    let all_at_once = NewQueue {
        name: "Wide".to_owned(),
        max_active: 8,
        directory: None,
        download_limit: None,
    };
    let queue = fixture.engine.create_queue(all_at_once).await.expect("create").id;
    let mut jobs = Vec::new();
    for url in &urls {
        jobs.push(fixture.add(url, Some(queue)).await);
    }

    // 125 B/s each, in 250 B pieces: two connections receive every 4 s,
    // inside half of `connections.stall_after`.
    fixture.delivered(8 * BLOCK * 2).await;
    for id in jobs {
        let shown = fixture.engine.connections(id).await.expect("connections");
        let statuses: Vec<_> = shown.connections.iter().map(|shown| shown.status).collect();
        assert!(statuses.len() <= 2, "{statuses:?}");
        assert!(!statuses.contains(&ConnectionStatus::Stalled), "{statuses:?}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_job_gets_its_connections_back_once_the_limit_is_lifted() {
    const A: &str = "https://example.com/a.bin";
    let quick_to_stall = Settings {
        stall_after: Duration::from_secs(1),
        ..settings(4)
    };
    let fixture = Limited::start(Flowing::default().serving(A, 16 * BLOCK), quick_to_stall).await;
    fixture
        .engine
        .set_download_limit(Some(1_000))
        .await
        .expect("limit");
    let id = fixture.add(A, None).await;

    // 1 KB/s in 250 B pieces: two connections receive every half second.
    // One has passed its first chunk. Each has eight blocks left to split
    // with the two that open once the limit is lifted.
    fixture.delivered(3 * CHUNK).await;
    assert_eq!(fixture.protocol.opens(A).len(), 2);
    fixture
        .protocol
        .hold_after(*fixture.protocol.delivered().borrow());
    fixture.engine.set_download_limit(None).await.expect("lift");
    fixture.protocol.opened(4).await;
    fixture.protocol.release();

    fixture.completed(id, A).await;
}

#[tokio::test(start_paused = true)]
async fn a_job_runs_the_connections_its_own_limit_keeps_receiving() {
    const A: &str = "https://example.com/a.bin";
    let quick_to_stall = Settings {
        stall_after: Duration::from_secs(1),
        ..settings(4)
    };
    let fixture = Limited::start(Flowing::default().serving(A, 16 * BLOCK), quick_to_stall).await;
    let job = AddJob {
        input: Locator::parse(A).expect("fixture URL"),
        directory: None,
        queue: None,
    };
    let own = NewJob {
        download_limit: Some(1_000),
        ..NewJob::from(job)
    };
    let id = fixture.engine.add(own).await.expect("add").id;

    // As under the engine's limit above: two connections at 1 KB/s.
    fixture.delivered(3 * CHUNK).await;
    assert_eq!(fixture.protocol.opens(A).len(), 2);
    fixture
        .protocol
        .hold_after(*fixture.protocol.delivered().borrow());
    let cleared = JobChange {
        download_limit: Some(None),
        ..JobChange::default()
    };
    fixture.engine.update_job(id, cleared).await.expect("clear");
    fixture.protocol.opened(4).await;
    fixture.protocol.release();

    fixture.completed(id, A).await;
}

#[tokio::test(start_paused = true)]
async fn a_sibling_held_by_its_own_limit_leaves_the_rest_of_the_queue_to_a_job() {
    const SLOW: &str = "https://example.com/slow.bin";
    const QUICK: &str = "https://example.com/quick.bin";
    let every_second = Settings {
        stall_after: Duration::from_secs(2),
        ..settings(8)
    };
    let protocol = Flowing::default()
        .serving(SLOW, 16 * BLOCK)
        .serving(QUICK, 64 * BLOCK);
    let fixture = Limited::start(protocol, every_second).await;
    let limited = NewQueue {
        name: "Limited".to_owned(),
        max_active: 2,
        directory: None,
        download_limit: Some(64_000),
    };
    let queue = fixture.engine.create_queue(limited).await.expect("create").id;
    let slow = AddJob {
        input: Locator::parse(SLOW).expect("fixture URL"),
        directory: None,
        queue: Some(queue),
    };
    let held = NewJob {
        download_limit: Some(1_000),
        ..NewJob::from(slow)
    };
    fixture.engine.add(held).await.expect("add");
    fixture.delivered(CHUNK).await;
    fixture.add(QUICK, Some(queue)).await;

    // The sibling takes 1 KB/s, so the job gets 63 KB/s in 16 KB pieces:
    // three connections receive every second, half of `stall_after`. An
    // even split, 32 KB/s, keeps two.
    fixture.delivered(8 * BLOCK).await;
    assert_eq!(fixture.protocol.opens(QUICK).len(), 3);
}
