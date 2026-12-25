use std::net::SocketAddr;
use std::time::Duration;

use bw_core::torrent::announce::{AnnounceReply, TrackerError, TrackerErrorKind};
use bw_testkit::fakes::Announced;
use bw_testkit::torrent::{Bencode, TorrentBuilder};
use url::Url;

use super::swarm::SwarmFixture;

pub fn url(text: &str) -> Url {
    Url::parse(text).expect("a tracker URL")
}

/// The torrent `builder` makes, announcing to `tiers` (BEP 12).
pub fn tiered(builder: &TorrentBuilder, tiers: &[&[&str]]) -> Vec<u8> {
    let mut root = builder.root();
    let list = tiers
        .iter()
        .map(|tier| Bencode::List(tier.iter().map(|url| Bencode::text(url)).collect()));
    root.insert("announce-list", Bencode::List(list.collect()));
    root.insert("announce", Bencode::text(tiers[0][0]));
    root.encode()
}

pub fn answer(interval: Duration, peers: &[SocketAddr]) -> Result<AnnounceReply, TrackerError> {
    Ok(AnnounceReply {
        interval,
        peers: peers.to_vec(),
        ..AnnounceReply::default()
    })
}

pub fn unreachable() -> Result<AnnounceReply, TrackerError> {
    Err(TrackerError::new(TrackerErrorKind::Unreachable, "no answer"))
}

impl SwarmFixture {
    pub async fn announces(&self, count: usize) -> Vec<Announced> {
        let tracker = &self.tracker;
        self.watch()
            .until("the announces", async || {
                let announced = tracker.announced();
                if announced.len() >= count {
                    Ok(announced)
                } else {
                    Err(format!("{announced:?}"))
                }
            })
            .await
    }
}
