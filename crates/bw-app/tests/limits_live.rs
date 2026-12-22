//! F-2.4: limits change while downloads run, a paused download resumes
//! under its limit, and the lowest limit starves no one.

mod support;

use std::time::Duration;

use bw_app::{ConnectionStatus, NewQueue, Placement, QueueChange};
use bw_core::ids::JobId;
use bw_core::job::State;
use support::flowing::Flowing;
use support::limited::{Limited, assert_rate, settings};
use tokio::time::Instant;

const A: &str = "https://example.com/a.bin";
const B: &str = "https://example.com/b.bin";
/// What [`Flowing`] sends at a time.
const CHUNK: u64 = 4 * 1024;
/// F-2.4: a changed limit takes effect within this.
const TAKES_EFFECT: Duration = Duration::from_secs(1);

#[tokio::test(start_paused = true)]
async fn a_lowered_limit_holds_from_the_change_on() {
    // At 1 MB/s a job pays in 64 KiB blocks. Held by the server just past
    // the fifth, it has paid for most of the sixth when the limit falls:
    // two seconds' worth at the new limit.
    const BLOCK: u64 = 64 * 1024;
    const LENGTH: u64 = 1_336_000;
    let held = 5 * BLOCK + 1_000;
    let fixture = Limited::start(Flowing::default().serving(A, LENGTH), settings(1)).await;
    fixture.protocol.hold_after(held);
    fixture
        .engine
        .set_download_limit(Some(1_000_000))
        .await
        .expect("limit");
    let id = fixture.add(A, None).await;

    fixture.stopped().await;
    fixture
        .engine
        .set_download_limit(Some(32_000))
        .await
        .expect("limit");
    let released = Instant::now();
    fixture.protocol.release();
    let done = fixture.completed(id, A).await;

    assert_rate(LENGTH - held, done - released, 32_000);
}

#[tokio::test(start_paused = true)]
async fn a_limit_set_while_a_download_runs_unlimited_holds_from_then_on() {
    const BLOCK: u64 = 64 * 1024;
    const LENGTH: u64 = 16 * BLOCK;
    const LIMIT: u64 = 64_000;
    let fixture = Limited::start(Flowing::default().serving(A, LENGTH), settings(1)).await;
    fixture.protocol.hold_after(BLOCK);
    let id = fixture.add(A, None).await;

    fixture.stopped().await;
    fixture
        .engine
        .set_download_limit(Some(LIMIT))
        .await
        .expect("limit");
    let released = Instant::now();
    fixture.protocol.release();
    let done = fixture.completed(id, A).await;

    assert_rate(LENGTH - BLOCK, done - released, LIMIT);
}

#[tokio::test(start_paused = true)]
async fn a_limit_lowered_under_eight_downloads_owes_nothing_reserved_before() {
    // One stream has passed a chunk at 10 MB/s and reserved a 64 KiB block
    // ahead; at 1 KB/s that block alone would hold every job for a minute.
    const LENGTH: u64 = 32_000;
    let (fixture, jobs) = eight_under(10_000_000, LENGTH, Some(CHUNK)).await;
    fixture.streams_stopped(8).await;

    fixture
        .engine
        .set_download_limit(Some(1_000))
        .await
        .expect("limit");
    let lowered = Instant::now();
    fixture.protocol.release();
    let mut last = lowered;
    for (id, url) in &jobs {
        last = last.max(fixture.completed(*id, url).await);
    }

    assert_rate(8 * LENGTH - CHUNK, last - lowered, 1_000);
}

/// Eight downloads of `length` bytes each under `limit`, the server
/// holding back what is past `held`.
async fn eight_under(limit: u64, length: u64, held: Option<u64>) -> (Limited, Vec<(JobId, String)>) {
    let urls: Vec<String> = (0..8)
        .map(|index| format!("https://example.com/{index}.bin"))
        .collect();
    let protocol = urls
        .iter()
        .fold(Flowing::default(), |protocol, url| protocol.serving(url, length));
    let fixture = Limited::start(protocol, settings(1)).await;
    if let Some(held) = held {
        fixture.protocol.hold_after(held);
    }
    fixture
        .engine
        .set_download_limit(Some(limit))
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
    for url in urls {
        jobs.push((fixture.add(&url, Some(queue)).await, url));
    }
    (fixture, jobs)
}

#[tokio::test(start_paused = true)]
async fn a_raised_or_removed_limit_frees_waiting_downloads_at_once() {
    for raised in [Some(10_000_000), None] {
        let (fixture, jobs) = eight_under(1_000, 96_000, None).await;

        // Every job has passed its first chunk and waits on the limiter.
        let changed = fixture.delivered(8 * CHUNK + 1).await;
        fixture.engine.set_download_limit(raised).await.expect("limit");

        for (id, url) in &jobs {
            let done = fixture.completed(*id, url).await;
            assert!(
                done - changed <= TAKES_EFFECT,
                "{raised:?} took {:?}",
                done - changed
            );
        }
    }
}

#[tokio::test(start_paused = true)]
async fn a_queue_limit_changed_mid_download_applies_at_once() {
    let fixture = Limited::start(Flowing::default().serving(A, 960_000), settings(2)).await;
    let new = NewQueue {
        name: "Night".to_owned(),
        max_active: 1,
        directory: None,
        download_limit: Some(1_000),
    };
    let queue = fixture.engine.create_queue(new).await.expect("create").id;
    let id = fixture.add(A, Some(queue)).await;

    let changed = fixture.delivered(8_000).await;
    let lifted = QueueChange {
        download_limit: Some(None),
        ..QueueChange::default()
    };
    fixture.engine.update_queue(queue, lifted).await.expect("update");

    let done = fixture.completed(id, A).await;
    assert!(done - changed <= TAKES_EFFECT, "took {:?}", done - changed);
}

#[tokio::test(start_paused = true)]
async fn a_job_moved_out_of_a_limited_queue_leaves_its_limit() {
    let fixture = Limited::start(Flowing::default().serving(A, 960_000), settings(2)).await;
    let new = NewQueue {
        name: "Night".to_owned(),
        max_active: 1,
        directory: None,
        download_limit: Some(1_000),
    };
    let queue = fixture.engine.create_queue(new).await.expect("create").id;
    let id = fixture.add(A, Some(queue)).await;

    let moved = fixture.delivered(8_000).await;
    let default = fixture.engine.default_queue();
    fixture
        .engine
        .move_jobs(&[id], default, Placement::Bottom)
        .await
        .expect("move");

    let done = fixture.completed(id, A).await;
    assert!(done - moved <= TAKES_EFFECT, "took {:?}", done - moved);
}

#[tokio::test(start_paused = true)]
async fn a_job_moved_while_it_probes_starts_under_its_new_queue() {
    let fixture = Limited::start(Flowing::default().serving(A, 960_000), settings(2)).await;
    let new = NewQueue {
        name: "Night".to_owned(),
        max_active: 1,
        directory: None,
        download_limit: Some(1_000),
    };
    let queue = fixture.engine.create_queue(new).await.expect("create").id;
    fixture.protocol.hold_probes();
    let start = Instant::now();
    let id = fixture.add(A, Some(queue)).await;

    fixture.protocol.probe_held().await;
    let default = fixture.engine.default_queue();
    fixture
        .engine
        .move_jobs(&[id], default, Placement::Bottom)
        .await
        .expect("move");
    fixture.protocol.release_probes();

    assert_eq!(
        fixture.completed(id, A).await,
        start,
        "nothing waited for the old queue's limit"
    );
}

#[tokio::test(start_paused = true)]
async fn a_paused_download_resumes_under_its_limit() {
    let fixture = Limited::start(Flowing::default().serving(A, 960_000), settings(2)).await;
    fixture
        .engine
        .set_download_limit(Some(32_000))
        .await
        .expect("limit");
    let id = fixture.add(A, None).await;

    fixture.delivered(320_000).await;
    fixture.engine.pause(id).await.expect("pause");
    let paused = fixture
        .until(id, |job| matches!(job.state, State::Paused { .. }))
        .await;
    assert!(
        paused.completed_bytes > 0,
        "the download resumes from where it was"
    );
    let resumed = Instant::now();
    fixture.engine.resume(id).await.expect("resume");
    let done = fixture.completed(id, A).await;

    assert_rate(960_000 - paused.completed_bytes, done - resumed, 32_000);
}

#[tokio::test(start_paused = true)]
async fn at_the_lowest_limit_every_job_moves_and_none_shows_stalled() {
    let length = 4 * 64 * 1024;
    let protocol = Flowing::default().serving(A, length).serving(B, length);
    let fixture = Limited::start(protocol, settings(4)).await;
    fixture
        .engine
        .set_download_limit(Some(1_000))
        .await
        .expect("limit");

    let start = Instant::now();
    let (first, second) = (fixture.add(A, None).await, fixture.add(B, None).await);

    fixture.delivered(length).await;
    for id in [first, second] {
        let shown = fixture.engine.connections(id).await.expect("connections");
        let statuses: Vec<_> = shown
            .connections
            .iter()
            .map(|connection| connection.status)
            .collect();
        assert!(!statuses.contains(&ConnectionStatus::Stalled), "{statuses:?}");
    }
    // Each is timed when it completes, whichever completes first.
    let (first_done, second_done) = tokio::join!(fixture.completed(first, A), fixture.completed(second, B));
    assert_rate(2 * length, first_done - start, 1_000);
    assert_rate(2 * length, second_done - start, 1_000);
}
