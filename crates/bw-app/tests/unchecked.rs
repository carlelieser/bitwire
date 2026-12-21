//! A response checked against its `Content-Digest` counts none of its
//! bytes until its last covered byte is read and matches (ARCHITECTURE
//! §7.6). Whatever ends it sooner leaves those bytes to fetch again. The
//! server here sends no whole-file digest, so nothing later would catch a
//! bad byte that slipped through.

mod support;

use std::sync::Arc;

use bw_core::job::{Failure, JobErrorKind, State};
use bw_testkit::fakes::FNV1A_32;
use support::served::{Fixture, Served, Setup, UNIT, body, stopped_at};
use support::{idle, within};

/// Serves `len` bytes whose streams give an FNV-1a 32 content digest of
/// the right bytes, and whose first download from byte 0 flips that byte.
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
    assert_eq!(paused.completed_bytes, 0, "unchecked bytes were kept");

    protocol.gate.send_replace(true);
    fixture.engine.resume(id).await.expect("resume");
    assert_eq!(fixture.settled(id).await.state, State::Complete);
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

    assert_eq!(fixture.settled(id).await.state, State::Complete);
    assert_eq!(protocol.opens(), [0], "the next engine trusted unchecked bytes");
    assert_eq!(placed(&fixture).as_deref(), Some(&body(4 * UNIT)[..]));
}

/// The second range ends while the first is held under its check: the
/// idle connection does not split the checked response, which then fails
/// its digest and is fetched again whole.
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
    fixture.until(id, |job| job.completed_bytes == 4 * UNIT).await;
    idle().await;
    assert_eq!(protocol.opens(), [0, 4 * UNIT], "the checked response was split");

    protocol.gate.send_replace(true);
    assert_eq!(fixture.settled(id).await.state, State::Complete);
    assert_eq!(placed(&fixture).as_deref(), Some(&body(8 * UNIT)[..]));
}

/// In the endgame a racer takes the last block of a response held under
/// its check. The racer's bytes count once its own response matches; the
/// raced response never finishes, so its bytes are fetched again within
/// the same attempt.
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

    assert_eq!(fixture.settled(id).await.state, State::Complete);
    // The raced range goes back in line whole; the idle connection takes
    // half of it before its request goes out.
    assert_eq!(protocol.opens(), [0, 32 * UNIT, 31 * UNIT, 0, 15 * UNIT]);
    assert_eq!(protocol.probes(), 1, "the attempt ended short and was retried");
    assert_eq!(placed(&fixture).as_deref(), Some(&body(64 * UNIT)[..]));
}

/// A response that keeps dropping before its end saves nothing, so each
/// drop uses up one of the range's retries even while another connection
/// runs.
#[tokio::test(start_paused = true)]
async fn a_checked_response_that_keeps_dropping_uses_up_its_retries() {
    let protocol = Arc::new(Served {
        content_digest: Some(FNV1A_32.clone()),
        fail_at: 3 * UNIT,
        gate_at: 6 * UNIT,
        ..Served::new(body(8 * UNIT), Vec::new())
    });
    let setup = Setup {
        connections: 2,
        ..Setup::new(protocol.clone())
    };
    let fixture = Fixture::start(setup).await;
    let id = fixture.add().await;

    let failed = fixture.settled(id).await;
    assert_eq!(
        failed.state,
        State::Failed(Failure {
            kind: JobErrorKind::Network,
            failed_step: None,
        })
    );
    let tries = protocol.opens().iter().filter(|at| **at == 0).count();
    assert_eq!(tries, 11, "the first try and retry.max_attempts more");
}

/// A `200` to a range request gives the digest of the whole body, which a
/// read of the range cannot check: the response is refused, and nothing
/// of it counts.
#[tokio::test(start_paused = true)]
async fn digests_of_more_than_the_range_asked_for_refuse_the_response() {
    let protocol = Arc::new(Served {
        is_digesting_whole_body: true,
        ..corrupting(8 * UNIT)
    });
    let setup = Setup {
        connections: 2,
        ..Setup::new(protocol.clone())
    };
    let fixture = Fixture::start(setup).await;
    let id = fixture.add().await;

    let failed = fixture.settled(id).await;
    assert_eq!(
        failed.state,
        State::Failed(Failure {
            kind: JobErrorKind::Network,
            failed_step: None,
        })
    );
    assert_eq!(failed.completed_bytes, 0);
    assert_eq!(placed(&fixture), None);
}
