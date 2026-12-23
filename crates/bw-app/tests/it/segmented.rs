use crate::support;

use crate::support::{BLOCK, Fixture, GatedProtocol, Setup, URL, body, folder};
use bw_app::{AddJob, Settings};
use bw_core::job::State;
use bw_core::locator::Locator;

fn add() -> AddJob {
    AddJob {
        input: Locator::parse(URL).expect("fixture URL"),
        directory: None,
        queue: None,
    }
}

/// Up to `connections` connections that split down to single blocks.
fn splitting(connections: usize) -> Setup {
    Setup {
        settings: Settings {
            connections_per_job: connections,
            min_segment: BLOCK,
            ..support::settings()
        },
        ..Setup::default()
    }
}

fn sorted(mut ranges: Vec<std::ops::Range<u64>>) -> Vec<std::ops::Range<u64>> {
    ranges.sort_by_key(|range| range.start);
    ranges
}

#[tokio::test(start_paused = true)]
async fn a_job_opens_one_range_per_connection() {
    let fixture = Fixture::start_with(splitting(8), GatedProtocol::open()).await;

    let job = fixture.engine.add(add()).await.expect("add");
    fixture.wait_for_state(job.id, State::Complete).await;

    let blocks: Vec<_> = (0..4).map(|block| block * BLOCK..(block + 1) * BLOCK).collect();
    assert_eq!(
        sorted(fixture.protocol.opens()),
        blocks,
        "four blocks make four segments of one block"
    );
    let file = fixture.storage.file(&folder().join("file.bin"));
    assert_eq!(file.as_deref(), Some(&body()[..]));
}

#[tokio::test(start_paused = true)]
async fn a_finished_connection_takes_half_of_the_largest_remaining_range() {
    let fixture = Fixture::start_with(splitting(2), GatedProtocol::gated_at(2 * BLOCK)).await;
    let job = fixture.engine.add(add()).await.expect("add");

    // The first half finishes; the second waits at its start, so the idle
    // connection takes its last block, and that block arrives too.
    fixture
        .wait_for(job.id, |job| job.completed_bytes == 3 * BLOCK)
        .await;
    fixture.protocol.release();
    fixture.wait_for_state(job.id, State::Complete).await;

    let expected = vec![0..2 * BLOCK, 2 * BLOCK..4 * BLOCK, 3 * BLOCK..4 * BLOCK];
    assert_eq!(sorted(fixture.protocol.opens()), expected);
    let file = fixture.storage.file(&folder().join("file.bin"));
    assert_eq!(
        file.as_deref(),
        Some(&body()[..]),
        "the two connections together wrote the whole file"
    );
}

#[tokio::test(start_paused = true)]
async fn a_source_without_ranges_uses_one_connection() {
    let fixture = Fixture::start_with(splitting(8), GatedProtocol::open().without_ranges()).await;

    let job = fixture.engine.add(add()).await.expect("add");
    fixture.wait_for_state(job.id, State::Complete).await;

    assert_eq!(fixture.protocol.opens(), vec![0..4 * BLOCK]);
}
