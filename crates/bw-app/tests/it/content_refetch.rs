//! How a range that fails its `Content-Digest` is fetched again
//! (ARCHITECTURE §7.6): its bytes in one request, which no connection
//! splits first, so the second check covers the bytes of the first and
//! failing it with other bytes fails the job, whichever connection is free.

use std::sync::Arc;

use crate::support::served::{
    Dropping, EndGates, Fixture, Served, Setup, UNIT, body, both_orders, checksum, fnv,
};
use crate::support::{idle, within};
use bw_core::checksum::ChecksumScope;
use bw_core::job::{Failure, JobErrorKind, State};
use bw_testkit::fakes::{FNV1A_32, FNV1A_64};
use tokio::sync::watch;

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

/// Returns once `what` waits at the gate.
async fn reached(protocol: &Served, what: &str) {
    let mut reached = protocol.reached.subscribe();
    let is_reached = within(reached.wait_for(|is_held| *is_held)).await.is_some();
    assert!(is_reached, "{what} never reached the gate");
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
/// that piece is fetched again, apart from the rest of the range. The first
/// range's check ends before that piece's, and after.
#[tokio::test(start_paused = true)]
async fn a_failed_piece_is_fetched_again_apart_from_the_rest_of_its_range() {
    for order in both_orders(0, 3 * UNIT) {
        failed_piece_fetched_again(order).await;
    }
}

async fn failed_piece_fetched_again(order: [u64; 2]) {
    let protocol = Arc::new(Served {
        gate_at: UNIT,
        end_gates: EndGates::at(&[0, 3 * UNIT]),
        ..digested(6 * UNIT).await
    });
    let setup = Setup {
        connections: 2,
        piece: 4 * UNIT,
        ..Setup::new(protocol.clone())
    };
    let fixture = Fixture::start(setup).await;
    let id = fixture.add().await;
    reached(&protocol, "a response").await;
    fixture.engine.pause(id).await.expect("pause");
    protocol.bad_bytes_at.lock().expect("bad").extend([3 * UNIT; 2]);
    protocol.gate.send_replace(true);

    fixture.engine.resume(id).await.expect("resume");
    assert!(protocol.end_gates.end_in(&order).await, "{order:?}");
    let failed = fixture.settled(id).await;

    assert_eq!(failed.state, mismatch(), "{order:?}: {:?}", protocol.opens());
    let piece = failed.checksums.last().expect("the failed piece");
    assert_eq!(piece.scope, ChecksumScope::Range(3 * UNIT..4 * UNIT));
}

/// In the endgame a racer asks for the last block of the first range,
/// whose response waits at the gate, and its request waits too. The
/// response then goes on and drops a thousand bytes later; the racer's
/// response then fails its digest, its claims fewer bytes than the
/// digest covered. Those are fetched again as a shorter range, which
/// fails again: its bytes failed before, so the job fails.
#[tokio::test(start_paused = true)]
async fn bytes_a_racer_failed_failing_again_in_a_shorter_range_fail_the_job() {
    let cut = 31 * UNIT + 1000;
    let protocol = Arc::new(Served {
        gate_at: 31 * UNIT,
        is_gating_earlier_starts: true,
        held_open_at: 31 * UNIT,
        open_gate: Some(watch::Sender::new(false)),
        dropping: Arc::new(Dropping::new(63 * UNIT + 1000)),
        ..digested(64 * UNIT).await
    });
    let last = 32 * UNIT - 1;
    protocol.bad_byte_at.lock().expect("bad").extend([last; 3]);
    let setup = Setup {
        connections: 2,
        ..Setup::new(protocol.clone())
    };
    let fixture = Fixture::start(setup).await;
    let id = fixture.add().await;
    reached(&protocol, "the first range's response").await;
    protocol.reached.send_replace(false);
    reached(&protocol, "the racer's request").await;
    protocol.gate.send_replace(true);
    // The first range's response has dropped at `cut`.
    idle().await;

    let open_gate = protocol.open_gate.as_ref().expect("an open gate");
    open_gate.send_replace(true);
    let failed = fixture.settled(id).await;

    assert_eq!(failed.state, mismatch(), "{:?}", protocol.opens());
    assert_eq!(
        tries(&protocol, cut),
        1,
        "the racer's claims were not fetched again"
    );
    assert_eq!(fixture.storage.file(&fixture.target()), None);
}

/// Two ranges each fail once, with no byte in common, in either order:
/// each is fetched again once and the job completes.
#[tokio::test(start_paused = true)]
async fn bytes_failing_for_the_first_time_are_fetched_again_once() {
    for order in both_orders(0, 4 * UNIT) {
        let protocol = Arc::new(Served {
            end_gates: EndGates::at(&order),
            ..digested(8 * UNIT).await
        });
        protocol.bad_bytes_at.lock().expect("bad").extend([0, 4 * UNIT]);
        let setup = Setup {
            connections: 2,
            ..Setup::new(protocol.clone())
        };
        let fixture = Fixture::start(setup).await;
        let id = fixture.add().await;
        assert!(protocol.end_gates.end_in(&order).await, "{order:?}");

        let done = fixture.settled(id).await;

        assert_eq!(done.state, State::Complete, "{order:?}: {:?}", protocol.opens());
        assert_eq!(tries(&protocol, 0), 2);
        assert_eq!(tries(&protocol, 4 * UNIT), 2);
        let placed = fixture.storage.file(&fixture.target());
        assert_eq!(placed.as_deref(), Some(&body(8 * UNIT)[..]));
    }
}
