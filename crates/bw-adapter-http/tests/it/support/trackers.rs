//! A tracker client and the announce it sends in the tracker tests.

use std::sync::Arc;

use bw_adapter_http::{CertificateDer, Reach, TrackerClient};
use bw_core::ports::ClockPort;
use bw_core::torrent::announce::{Announce, AnnounceEvent};
use bw_runtime::TokioClock;

pub fn client(reach: Reach) -> TrackerClient {
    on_clock(reach, Arc::new(TokioClock))
}

pub fn on_clock(reach: Reach, clock: Arc<dyn ClockPort>) -> TrackerClient {
    trusting(Vec::new(), reach, clock)
}

pub fn trusting(
    roots: Vec<CertificateDer<'static>>,
    reach: Reach,
    clock: Arc<dyn ClockPort>,
) -> TrackerClient {
    TrackerClient::trusting(roots, clock, reach).expect("client builds")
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
