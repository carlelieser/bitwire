//! A server that sends no content digest gets the requests it got before
//! content checks (ARCHITECTURE §7.2): one per segment, split by an idle
//! connection whether or not its headers have come, even when its probe
//! gives a digest of the whole file.

use std::sync::Arc;
use std::time::Duration;

use crate::support::idle;
use crate::support::served::{BUSY_FOR, Dropping, Fixture, Served, Setup, UNIT, body, checksum, fnv};
use bw_core::job::State;
use bw_testkit::fakes::FNV1A_64;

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

/// Where each request started, in units, and when, counted from the first.
fn requests(protocol: &Served) -> Vec<(Duration, u64)> {
    let requested = protocol.requested.lock().expect("requests").clone();
    let first = requested.first().map(|(at, _)| *at).expect("a request");
    let since = |(at, start): &(tokio::time::Instant, u64)| (at.duration_since(first), start / UNIT);
    requested.iter().map(since).collect()
}

/// The second range is answered `503` with `Retry-After: 30` after the
/// first connection finished. The reply quiets the job before its
/// connection lets go, so the finished connection takes no half of the
/// refused range; with no connection left running the attempt ends, and
/// the next one, 30 s later, asks for the range on two connections.
#[tokio::test(start_paused = true)]
async fn a_retry_after_holds_back_every_range_until_it_ends() {
    let protocol = Arc::new(Served::new(body(8 * UNIT), Vec::new()));
    protocol.busy_at.lock().expect("busy").push(4 * UNIT);
    let setup = Setup {
        connections: 2,
        ..Setup::new(protocol.clone())
    };
    let fixture = Fixture::start(setup).await;
    let id = fixture.add().await;

    assert_eq!(fixture.settled(id).await.state, State::Complete);
    let zero = Duration::ZERO;
    assert_eq!(
        requests(&protocol),
        [(zero, 0), (zero, 4), (BUSY_FOR, 4), (BUSY_FOR, 6)]
    );
    assert_eq!(protocol.probes(), 2, "the attempt ended");
    assert_eq!(placed(&fixture).as_deref(), Some(&body(8 * UNIT)[..]));
}

/// A link that drops every three units: each drop comes after progress,
/// so it uses one try, not one more, and the job outlasts more drops than
/// it has tries, each retry asking from the last byte written.
#[tokio::test(start_paused = true)]
async fn drops_after_progress_each_use_one_try() {
    let protocol = Arc::new(Served {
        dropping: Arc::new(Dropping::new(3 * UNIT)),
        ..Served::new(body(16 * UNIT), Vec::new())
    });
    let setup = Setup {
        piece: UNIT,
        max_attempts: 2,
        ..Setup::new(protocol.clone())
    };
    let fixture = Fixture::start(setup).await;
    let id = fixture.add().await;

    let done = fixture.settled(id).await;
    assert_eq!(done.state, State::Complete, "{done:?}");
    assert_eq!(protocol.dropping.drops(), 5);
    let resumed = [0, 3 * UNIT, 6 * UNIT, 9 * UNIT, 12 * UNIT, 15 * UNIT];
    assert_eq!(protocol.opens(), resumed);
    assert_eq!(placed(&fixture).as_deref(), Some(&body(16 * UNIT)[..]));
}
