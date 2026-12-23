//! Once a job's responses give content digests, each request asks for one
//! piece (ARCHITECTURE §7.6): a drop costs at most that piece, and every
//! piece that passes its check counts at once.

use std::sync::Arc;

use crate::support::served::{Dropping, Fixture, Served, Setup, UNIT, body};
use crate::support::{idle, within};
use bw_core::job::State;
use bw_testkit::fakes::FNV1A_32;

fn digesting(len: u64) -> Served {
    Served {
        content_digest: Some(FNV1A_32.clone()),
        ..Served::new(body(len), Vec::new())
    }
}

fn placed(fixture: &Fixture) -> Option<Vec<u8>> {
    fixture.storage.file(&fixture.target())
}

async fn reached(protocol: &Served) {
    let mut reached = protocol.reached.subscribe();
    let is_reached = within(reached.wait_for(|is_held| *is_held)).await.is_some();
    assert!(is_reached, "no request reached the gate");
}

/// One connection over a link that drops every six units. Each drop costs
/// at most the piece under way, and each piece that passed is progress, so
/// the job outlasts more drops than it has tries.
#[tokio::test(start_paused = true)]
async fn a_single_connection_that_keeps_dropping_completes_piece_by_piece() {
    let protocol = Arc::new(Served {
        dropping: Arc::new(Dropping::new(6 * UNIT)),
        ..digesting(16 * UNIT)
    });
    let setup = Setup {
        piece: 4 * UNIT,
        max_attempts: 2,
        ..Setup::new(protocol.clone())
    };
    let fixture = Fixture::start(setup).await;
    let id = fixture.add().await;

    let done = fixture.settled(id).await;

    assert_eq!(done.state, State::Complete, "{done:?}");
    assert!(protocol.dropping.drops() > 2, "fewer drops than tries");
    assert_eq!(placed(&fixture).as_deref(), Some(&body(16 * UNIT)[..]));
}

/// Paused in the last piece, the job keeps every piece before it: the
/// resumed job asks only for the last.
#[tokio::test(start_paused = true)]
async fn a_pause_near_the_end_keeps_every_verified_piece() {
    let protocol = Arc::new(Served {
        gate_at: 7 * UNIT,
        ..digesting(8 * UNIT)
    });
    let setup = Setup {
        piece: 2 * UNIT,
        ..Setup::new(protocol.clone())
    };
    let fixture = Fixture::start(setup).await;
    let id = fixture.add().await;
    reached(&protocol).await;

    fixture.engine.pause(id).await.expect("pause");

    protocol.gate.send_replace(true);
    fixture.engine.resume(id).await.expect("resume");
    assert_eq!(fixture.settled(id).await.state, State::Complete);
    assert_eq!(
        protocol.opens().last(),
        Some(&(6 * UNIT)),
        "the resume asked again for kept pieces"
    );
    assert_eq!(placed(&fixture).as_deref(), Some(&body(8 * UNIT)[..]));
}

/// The first response's digest sets the job asking in pieces, the second
/// connection's request among them. That request gets no response until
/// the first connection is done; the idle first connection does not split
/// the range before its headers show the check that covers it, so no byte
/// is fetched twice.
#[tokio::test(start_paused = true)]
async fn a_range_asked_in_pieces_is_not_split_before_its_headers_arrive() {
    let protocol = Arc::new(Served {
        held_open_at: 4 * UNIT,
        ..digesting(8 * UNIT)
    });
    let setup = Setup {
        connections: 2,
        ..Setup::new(protocol.clone())
    };
    let fixture = Fixture::start(setup).await;
    let id = fixture.add().await;
    reached(&protocol).await;
    fixture.until(id, |job| job.completed_bytes >= 4 * UNIT).await;
    idle().await;

    protocol.gate.send_replace(true);

    assert_eq!(fixture.settled(id).await.state, State::Complete);
    let mut opens = protocol.opens();
    opens.sort_unstable();
    assert_eq!(opens, [0, 4 * UNIT], "the range was split before its headers");
    assert_eq!(placed(&fixture).as_deref(), Some(&body(8 * UNIT)[..]));
}

/// A job whose server sent a content digest in an earlier attempt asks
/// for one piece from the first request of the next: after the pause only
/// the first request, before any digest, was closed at its headers.
#[tokio::test(start_paused = true)]
async fn a_job_whose_server_sent_digests_asks_for_pieces_from_the_first_request() {
    let protocol = Arc::new(Served {
        gate_at: 3 * UNIT,
        ..digesting(8 * UNIT)
    });
    let setup = Setup {
        piece: 2 * UNIT,
        ..Setup::new(protocol.clone())
    };
    let fixture = Fixture::start(setup).await;
    let id = fixture.add().await;
    reached(&protocol).await;
    fixture.engine.pause(id).await.expect("pause");

    protocol.gate.send_replace(true);
    fixture.engine.resume(id).await.expect("resume");

    assert_eq!(fixture.settled(id).await.state, State::Complete);
    let pieces = [0, 0, 2 * UNIT, 2 * UNIT, 4 * UNIT, 6 * UNIT];
    assert_eq!(
        protocol.opens(),
        pieces,
        "the resumed attempt asked for more than a piece"
    );
    assert_eq!(placed(&fixture).as_deref(), Some(&body(8 * UNIT)[..]));
}

/// Three connections, in pieces once a response gives a digest. The
/// first range's response has no digest and waits at byte 5U; the last
/// range's request waits for its headers, held whole, and has more left
/// than the first.
/// The middle connection, done, splits the first range at once.
#[tokio::test(start_paused = true)]
async fn an_idle_connection_splits_another_range_when_the_largest_is_held() {
    let protocol = Arc::new(Served {
        undigested_before: 8 * UNIT,
        gate_at: 5 * UNIT,
        is_gating_earlier_starts: true,
        held_open_at: 12 * UNIT,
        ..digesting(16 * UNIT)
    });
    let setup = Setup {
        connections: 3,
        ..Setup::new(protocol.clone())
    };
    let fixture = Fixture::start(setup).await;
    let id = fixture.add().await;
    fixture.until(id, |job| job.completed_bytes >= 9 * UNIT).await;
    idle().await;
    let mut opens = protocol.opens();
    opens.sort_unstable();
    assert_eq!(opens, [0, 6 * UNIT, 8 * UNIT], "the free range was not split");

    protocol.gate.send_replace(true);

    assert_eq!(fixture.settled(id).await.state, State::Complete);
    assert_eq!(placed(&fixture).as_deref(), Some(&body(16 * UNIT)[..]));
}
