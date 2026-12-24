//! A tracker client over a fake network, the announce it sends, and how a
//! test steps an announce one poll at a time.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll, Waker};

use bw_adapter_http::{CertificateDer, TrackerClient};
use bw_core::time::Timestamp;
use bw_core::torrent::announce::{Announce, AnnounceEvent};
use bw_testkit::fakes::ManualClock;

use super::network::FakeNetwork;

/// A client over `network` on a clock that moves only when the test says.
pub fn on(network: &Arc<FakeNetwork>) -> (TrackerClient, Arc<ManualClock>) {
    trusting(network, Vec::new())
}

pub fn trusting(
    network: &Arc<FakeNetwork>,
    roots: Vec<CertificateDer<'static>>,
) -> (TrackerClient, Arc<ManualClock>) {
    let clock = Arc::new(ManualClock::new(Timestamp(0)));
    let client = TrackerClient::over(network.clone(), roots, clock.clone()).expect("client builds");
    (client, clock)
}

/// Polls `future` once. Over the in-memory network every step that can
/// go on does, so a pending announce is one waiting on the clock.
pub fn step<F: Future + ?Sized>(future: Pin<&mut F>) -> Poll<F::Output> {
    future.poll(&mut Context::from_waker(Waker::noop()))
}

pub fn started() -> Announce {
    Announce {
        info_hash: [0xab; 20],
        peer_id: *b"-BW0001-abcdefghijkl",
        port: 6881,
        uploaded: 1,
        downloaded: 2,
        left: 3,
        event: AnnounceEvent::Started,
        wanted: 50,
        key: 7,
        tracker_id: None,
    }
}
