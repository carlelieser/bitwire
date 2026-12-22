//! F-2.4: what a download reserved under a limit and never used goes back
//! to the limit, when its attempt ends or a read waiting for it is dropped.

mod support;

use bw_app::NewQueue;
use bw_core::job::State;
use support::flowing::Flowing;
use support::limited::{Limited, assert_rate, settings};
use tokio::time::Instant;

const LIMIT: u64 = 4_000;

#[tokio::test(start_paused = true)]
async fn downloads_one_after_another_get_the_whole_limit() {
    const LENGTH: u64 = 10_000;
    let urls: Vec<String> = (0..10)
        .map(|index| format!("https://example.com/{index}.bin"))
        .collect();
    let protocol = urls
        .iter()
        .fold(Flowing::default(), |protocol, url| protocol.serving(url, LENGTH));
    let fixture = Limited::start(protocol, settings(1)).await;
    fixture
        .engine
        .set_download_limit(Some(LIMIT))
        .await
        .expect("limit");
    let one_at_a_time = NewQueue {
        name: "Single".to_owned(),
        max_active: 1,
        directory: None,
        download_limit: None,
    };
    let queue = fixture
        .engine
        .create_queue(one_at_a_time)
        .await
        .expect("create")
        .id;

    let start = Instant::now();
    let mut jobs = Vec::new();
    for url in &urls {
        jobs.push((fixture.add(url, Some(queue)).await, url));
    }
    let mut last = start;
    for (id, url) in jobs {
        last = last.max(fixture.completed(id, url).await);
    }

    assert_rate(10 * LENGTH, last - start, LIMIT);
}

#[tokio::test(start_paused = true)]
async fn a_download_paused_while_it_waits_for_the_limit_owes_nothing_after() {
    const BLOCK: u64 = 64 * 1024;
    const CHUNK: u64 = 4 * 1024;
    const A: &str = "https://example.com/a.bin";
    let fixture = Limited::start(Flowing::default().serving(A, 4 * BLOCK), settings(1)).await;
    fixture
        .engine
        .set_download_limit(Some(LIMIT))
        .await
        .expect("limit");

    let id = fixture.add(A, None).await;
    // A paused download keeps whole blocks only.
    fixture.until(id, |job| job.completed_bytes >= 3 * BLOCK).await;
    let mut kept = 0;
    for _ in 0..4 {
        // The stream fetches a chunk and waits for the limit with it.
        let delivered = *fixture.protocol.delivered().borrow();
        fixture.delivered(delivered + CHUNK).await;
        fixture.engine.pause(id).await.expect("pause");
        let paused = fixture
            .until(id, |job| matches!(job.state, State::Paused { .. }))
            .await;
        kept = paused.completed_bytes;
        fixture.engine.resume(id).await.expect("resume");
    }
    let resumed = Instant::now();
    let done = fixture.completed(id, A).await;

    assert_rate(4 * BLOCK - kept, done - resumed, LIMIT);
}
