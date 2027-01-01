//! The server here sends no whole-file digest, so nothing later would catch a
//! bad byte that slipped through.

use std::sync::Arc;

use crate::support::served::{Fixture, Served, Setup, UNIT, body, stopped_at};
use crate::support::{idle, within};
use bw_core::checksum::ChecksumScope;
use bw_core::job::State;
use bw_testkit::fakes::FNV1A_32;

fn corrupting(len: u64) -> Served {
    Served {
        content_digest: Some(FNV1A_32.clone()),
        corrupt_downloads: 1,
        ..Served::new(body(len), Vec::new())
    }
}

async fn reached(protocol: &Served) {
    let mut reached = protocol.reached.subscribe();
    let is_reached = within(reached.wait_for(|is_held| *is_held)).await.is_some();
    assert!(is_reached, "no stream reached the gate");
}

fn placed(fixture: &Fixture) -> Option<Vec<u8>> {
    fixture.storage.file(&fixture.target())
}

#[tokio::test(start_paused = true)]
async fn a_response_paused_before_its_end_counts_none_of_its_bytes() {
    let protocol = Arc::new(Served {
        gate_at: 2 * UNIT,
        ..corrupting(4 * UNIT)
    });
    let fixture = Fixture::start(Setup::new(protocol.clone())).await;
    let id = fixture.add().await;
    reached(&protocol).await;

    fixture.engine.pause(id).await.expect("pause");
    let paused = fixture.engine.job(id).await.expect("job");
    assert_eq!(paused.content.completed_bytes, 0, "unchecked bytes were kept");

    protocol.gate.send_replace(true);
    fixture.engine.resume(id).await.expect("resume");
    assert_eq!(fixture.settled(id).await.status.state, State::Complete);
    assert_eq!(placed(&fixture).as_deref(), Some(&body(4 * UNIT)[..]));
}

#[tokio::test(start_paused = true)]
async fn a_response_cut_by_an_engine_stop_is_fetched_again_by_the_next_engine() {
    let (id, state, storage) = stopped_at(Served {
        gate_at: 2 * UNIT,
        ..corrupting(4 * UNIT)
    })
    .await;
    let protocol = Arc::new(Served {
        content_digest: Some(FNV1A_32.clone()),
        ..Served::new(body(4 * UNIT), Vec::new())
    });
    let fixture = Fixture::start(Setup {
        state,
        storage,
        ..Setup::new(protocol.clone())
    })
    .await;

    assert_eq!(fixture.settled(id).await.status.state, State::Complete);
    assert_eq!(protocol.opens(), [0], "the next engine trusted unchecked bytes");
    assert_eq!(placed(&fixture).as_deref(), Some(&body(4 * UNIT)[..]));
}

#[tokio::test(start_paused = true)]
async fn a_response_under_check_is_not_split() {
    let protocol = Arc::new(Served {
        gate_at: 2 * UNIT,
        is_gating_earlier_starts: true,
        ..corrupting(8 * UNIT)
    });
    let setup = Setup {
        connections: 2,
        ..Setup::new(protocol.clone())
    };
    let fixture = Fixture::start(setup).await;
    let id = fixture.add().await;
    reached(&protocol).await;
    fixture.until(id, |job| job.content.completed_bytes == 4 * UNIT).await;
    idle().await;
    assert_eq!(protocol.opens(), [0, 4 * UNIT], "the checked response was split");

    protocol.gate.send_replace(true);
    assert_eq!(fixture.settled(id).await.status.state, State::Complete);
    assert_eq!(placed(&fixture).as_deref(), Some(&body(8 * UNIT)[..]));
}

#[tokio::test(start_paused = true)]
async fn the_bytes_of_a_raced_response_that_never_finishes_are_fetched_again() {
    let protocol = Arc::new(Served {
        gate_at: 31 * UNIT,
        is_gating_earlier_starts: true,
        ..corrupting(64 * UNIT)
    });
    let setup = Setup {
        connections: 2,
        ..Setup::new(protocol.clone())
    };
    let fixture = Fixture::start(setup).await;
    let id = fixture.add().await;

    assert_eq!(fixture.settled(id).await.status.state, State::Complete);
    let raced = protocol.opens().iter().filter(|at| **at == 0).count();
    assert_eq!(raced, 2, "the raced response's bytes were not fetched again");
    assert_eq!(protocol.probes(), 1, "the attempt ended short and was retried");
    assert_eq!(placed(&fixture).as_deref(), Some(&body(64 * UNIT)[..]));
}

#[tokio::test(start_paused = true)]
async fn digests_of_more_than_the_range_asked_for_twice_are_ignored() {
    let protocol = Arc::new(Served {
        is_digesting_whole_body: true,
        content_digest: Some(FNV1A_32.clone()),
        ..Served::new(body(8 * UNIT), Vec::new())
    });
    let setup = Setup {
        connections: 2,
        ..Setup::new(protocol.clone())
    };
    let fixture = Fixture::start(setup).await;
    let id = fixture.add().await;

    let done = fixture.settled(id).await;
    assert_eq!(done.status.state, State::Complete, "{done:?}");
    assert!(done.content.ignores_content_digest);
    let ignored = done
        .content.checksums
        .iter()
        .find(|checksum| checksum.scope != ChecksumScope::WholeFile);
    let is_recorded = ignored.is_some_and(|ignored| ignored.scope == ChecksumScope::Range(0..8 * UNIT));
    assert!(is_recorded, "{:?}", done.content.checksums);
    assert_eq!(protocol.probes(), 1, "the attempt ended");
    let mut opens = protocol.opens();
    opens.sort_unstable();
    assert_eq!(opens, [0, 0, 4 * UNIT], "the range was asked for more than twice");
    assert_eq!(placed(&fixture).as_deref(), Some(&body(8 * UNIT)[..]));
}

#[tokio::test(start_paused = true)]
async fn ignoring_digests_that_cover_more_than_asked_ends_piece_requests() {
    let (id, state, storage) = stopped_at(Served {
        gate_at: UNIT,
        content_digest: Some(FNV1A_32.clone()),
        ..Served::new(body(8 * UNIT), Vec::new())
    })
    .await;
    let protocol = Arc::new(Served {
        is_digesting_whole_body: true,
        content_digest: Some(FNV1A_32.clone()),
        ..Served::new(body(8 * UNIT), Vec::new())
    });
    let setup = Setup {
        state,
        storage,
        piece: UNIT,
        ..Setup::new(protocol.clone())
    };
    let fixture = Fixture::start(setup).await;

    let done = fixture.settled(id).await;
    assert_eq!(done.status.state, State::Complete, "{done:?}");
    assert_eq!(protocol.opens(), [0, 0, UNIT], "pieces went on after the ignore");
    assert_eq!(placed(&fixture).as_deref(), Some(&body(8 * UNIT)[..]));
}

/// A response that ends before the last byte its digest covers was cut short,
/// not wrong, so it uses none of the content check's budget.
#[tokio::test(start_paused = true)]
async fn a_response_ending_before_its_digest_does_is_fetched_again() {
    let protocol = Arc::new(Served {
        content_digest: Some(FNV1A_32.clone()),
        ..Served::new(body(4 * UNIT), Vec::new())
    });
    protocol
        .truncated_at
        .lock()
        .expect("truncated")
        .extend([2 * UNIT, 2 * UNIT]);
    let fixture = Fixture::start(Setup::new(protocol.clone())).await;
    let id = fixture.add().await;

    let done = fixture.settled(id).await;

    assert_eq!(done.status.state, State::Complete, "{done:?}");
    assert_eq!(placed(&fixture).as_deref(), Some(&body(4 * UNIT)[..]));
}
