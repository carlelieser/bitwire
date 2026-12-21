//! A server that sends no content digest gets the requests it got before
//! content checks (ARCHITECTURE §7.2): one per segment, split by an idle
//! connection whether or not its headers have come, even when its probe
//! gives a digest of the whole file.

mod support;

use std::sync::Arc;

use bw_core::job::State;
use bw_testkit::fakes::FNV1A_64;
use support::idle;
use support::served::{Fixture, Served, Setup, UNIT, body, checksum, fnv};

fn placed(fixture: &Fixture) -> Option<Vec<u8>> {
    fixture.storage.file(&fixture.target())
}

/// However small a checked piece, a job that never sees a digest asks
/// for each segment whole.
#[tokio::test(start_paused = true)]
async fn each_segment_is_asked_for_whole() {
    let protocol = Arc::new(Served::new(body(8 * UNIT), Vec::new()));
    let setup = Setup {
        connections: 2,
        piece: UNIT,
        ..Setup::new(protocol.clone())
    };
    let fixture = Fixture::start(setup).await;
    let id = fixture.add().await;

    assert_eq!(fixture.settled(id).await.state, State::Complete);
    let mut opens = protocol.opens();
    opens.sort_unstable();
    assert_eq!(opens, [0, 4 * UNIT]);
    assert_eq!(placed(&fixture).as_deref(), Some(&body(8 * UNIT)[..]));
}

/// A `Repr-Digest` from the probe describes the whole file, not the
/// responses: with no content digest the segments are asked for whole.
#[tokio::test(start_paused = true)]
async fn a_digest_of_the_whole_file_alone_asks_for_each_segment_whole() {
    let whole = checksum(FNV1A_64.clone(), fnv(&body(8 * UNIT)).await);
    let protocol = Arc::new(Served::new(body(8 * UNIT), vec![whole]));
    let setup = Setup {
        connections: 2,
        piece: UNIT,
        ..Setup::new(protocol.clone())
    };
    let fixture = Fixture::start(setup).await;
    let id = fixture.add().await;

    let done = fixture.settled(id).await;
    assert_eq!(done.state, State::Complete);
    let mut opens = protocol.opens();
    opens.sort_unstable();
    assert_eq!(opens, [0, 4 * UNIT], "the segments were asked for in pieces");
    assert!(done.checksums.iter().all(|checksum| checksum.is_verified()));
    assert_eq!(placed(&fixture).as_deref(), Some(&body(8 * UNIT)[..]));
}

/// The second connection's request gets no response until the test lets
/// it. The first connection, done with its own range, takes half of that
/// one at once, headers or not, and once done, half of what is left.
#[tokio::test(start_paused = true)]
async fn an_idle_connection_splits_a_range_still_waiting_for_its_headers() {
    let protocol = Arc::new(Served {
        held_open_at: 4 * UNIT,
        ..Served::new(body(8 * UNIT), Vec::new())
    });
    let setup = Setup {
        connections: 2,
        ..Setup::new(protocol.clone())
    };
    let fixture = Fixture::start(setup).await;
    let id = fixture.add().await;
    fixture.until(id, |job| job.completed_bytes >= 4 * UNIT).await;
    idle().await;
    let split = [0, 6 * UNIT, 5 * UNIT];
    assert_eq!(protocol.opens(), split, "the waiting range was not split");

    protocol.gate.send_replace(true);

    assert_eq!(fixture.settled(id).await.state, State::Complete);
    assert_eq!(protocol.opens(), [0, 6 * UNIT, 5 * UNIT, 4 * UNIT]);
    assert_eq!(placed(&fixture).as_deref(), Some(&body(8 * UNIT)[..]));
}
