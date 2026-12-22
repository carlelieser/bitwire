//! How a range that fails its `Content-Digest` is fetched again
//! (ARCHITECTURE §7.6): its bytes in one request, which no connection
//! splits first, so the second check covers the bytes of the first and
//! failing it with other bytes fails the job, whichever connection is free.

mod support;

use std::sync::Arc;

use bw_core::checksum::ChecksumScope;
use bw_core::job::{Failure, JobErrorKind, State};
use bw_testkit::fakes::{FNV1A_32, FNV1A_64};
use support::served::{Fixture, Served, Setup, UNIT, body, checksum, fnv};
use support::{idle, within};

fn mismatch() -> State {
    State::Failed(Failure {
        kind: JobErrorKind::ChecksumMismatch,
        failed_step: None,
    })
}

/// Serves `len` bytes whose streams give an FNV-1a 32 content digest, and
/// whose probe gives the FNV-1a 64 digest of the whole body.
async fn digested(len: u64) -> Served {
    let whole = fnv(&body(len)).await;
    Served {
        content_digest: Some(FNV1A_32.clone()),
        ..Served::new(body(len), vec![checksum(FNV1A_64.clone(), whole)])
    }
}

/// How often a request started at `at`.
fn tries(protocol: &Served, at: u64) -> usize {
    protocol.opens().iter().filter(|start| **start == at).count()
}

/// The other connection ends before the first range fails, so a slot is
/// free when that range is fetched again: the range is not split with it.
#[tokio::test(start_paused = true)]
async fn a_range_failing_again_after_the_other_connection_ended_fails_the_job() {
    let protocol = Arc::new(Served {
        corrupt_downloads: 2,
        gate_at: 3 * UNIT,
        is_gating_earlier_starts: true,
        ..digested(8 * UNIT).await
    });
    let setup = Setup {
        connections: 2,
        ..Setup::new(protocol.clone())
    };
    let fixture = Fixture::start(setup).await;
    let id = fixture.add().await;
    fixture.until(id, |job| job.completed_bytes >= 4 * UNIT).await;
    // The other connection's end is handled before the first range fails.
    idle().await;

    protocol.gate.send_replace(true);
    let failed = fixture.settled(id).await;

    assert_eq!(failed.state, mismatch(), "{:?}", protocol.opens());
    assert_eq!(tries(&protocol, 0), 2, "the first fetch and one more");
    let piece = failed.checksums.last().expect("the failed piece");
    assert_eq!(piece.scope, ChecksumScope::Range(0..4 * UNIT));
}

/// The first range waits for its response, so the second is asked for
/// whole before any digest is seen, across a piece boundary: it is fetched
/// again whole, not as the piece it starts in.
#[tokio::test(start_paused = true)]
async fn a_failed_range_across_a_piece_boundary_is_fetched_again_whole() {
    let protocol = Arc::new(Served {
        held_open_at: 0,
        ..digested(6 * UNIT).await
    });
    protocol.bad_bytes_at.lock().expect("bad").extend([3 * UNIT; 2]);
    let setup = Setup {
        connections: 2,
        piece: 4 * UNIT,
        ..Setup::new(protocol.clone())
    };
    let fixture = Fixture::start(setup).await;
    let id = fixture.add().await;
    // The second range has been fetched, checked and fetched again.
    idle().await;

    protocol.gate.send_replace(true);
    let failed = fixture.settled(id).await;

    assert_eq!(failed.state, mismatch(), "{:?}", protocol.opens());
    assert_eq!(tries(&protocol, 3 * UNIT), 2, "the first fetch and one more");
    let piece = failed.checksums.last().expect("the failed piece");
    assert_eq!(piece.scope, ChecksumScope::Range(3 * UNIT..6 * UNIT));
}

/// A resumed job asks in pieces from its first request, so the second
/// range's first piece ends at a piece boundary short of the range: only
/// that piece is fetched again, apart from the rest of the range.
#[tokio::test(start_paused = true)]
async fn a_failed_piece_is_fetched_again_apart_from_the_rest_of_its_range() {
    let protocol = Arc::new(Served {
        gate_at: UNIT,
        ..digested(6 * UNIT).await
    });
    let setup = Setup {
        connections: 2,
        piece: 4 * UNIT,
        ..Setup::new(protocol.clone())
    };
    let fixture = Fixture::start(setup).await;
    let id = fixture.add().await;
    let mut reached = protocol.reached.subscribe();
    let is_reached = within(reached.wait_for(|is_held| *is_held)).await.is_some();
    assert!(is_reached, "no response reached the gate");
    fixture.engine.pause(id).await.expect("pause");
    protocol.bad_bytes_at.lock().expect("bad").extend([3 * UNIT; 2]);
    protocol.gate.send_replace(true);

    fixture.engine.resume(id).await.expect("resume");
    let failed = fixture.settled(id).await;

    assert_eq!(failed.state, mismatch(), "{:?}", protocol.opens());
    let piece = failed.checksums.last().expect("the failed piece");
    assert_eq!(piece.scope, ChecksumScope::Range(3 * UNIT..4 * UNIT));
}
