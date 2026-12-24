//! Where a torrent job finds peers besides its swarm: the trackers of its
//! `.torrent` and of the magnet link it was added with, and the link's
//! `x.pe` peers, which a private torrent never uses (BEP 27).

use std::net::SocketAddr;

use bw_core::torrent::{InfoHashes, Metainfo, MetainfoError, Sources, StoredMetainfo, TorrentRecord};
use url::Url;

#[derive(Clone, Debug, Default)]
pub(crate) struct AnnounceSources {
    /// BEP 12 tiers: the torrent's, then the magnet link's, without repeats.
    pub tiers: Vec<Vec<Url>>,
    /// `x.pe` peers, for a torrent that is not private.
    pub peers: Vec<SocketAddr>,
    /// What trackers know the torrent by.
    pub hashes: Vec<[u8; 20]>,
}

impl AnnounceSources {
    /// The sources of `record`, with its torrent's once known.
    pub fn of(record: &TorrentRecord, torrent: Option<(&Metainfo, &Sources)>, hashes: &InfoHashes) -> Self {
        let is_private = torrent.is_some_and(|(metainfo, _)| metainfo.is_private());
        let peers = match record.magnet().and_then(Result::ok) {
            Some(magnet) if !is_private => magnet.peers,
            _ => Vec::new(),
        };
        Self {
            tiers: tiers_of(record, torrent.map(|(_, sources)| sources)),
            peers,
            hashes: hashes.announce_hashes(),
        }
    }
}

/// The tiers of the torrent's trackers, then the magnet link's, each
/// tracker once.
pub(crate) fn tiers_of(record: &TorrentRecord, torrent: Option<&Sources>) -> Vec<Vec<Url>> {
    let magnet = record.magnet().and_then(Result::ok);
    let from_torrent = torrent.map(|sources| sources.trackers.tiers().to_vec());
    let from_magnet = magnet.map(|magnet| magnet.trackers.tiers().to_vec());
    let mut tiers: Vec<Vec<Url>> = Vec::new();
    for tier in from_torrent.into_iter().chain(from_magnet).flatten() {
        let mut fresh: Vec<Url> = Vec::new();
        for url in tier.iter().filter_map(|url| Url::parse(url).ok()) {
            let is_known = tiers.iter().flatten().chain(&fresh).any(|known| *known == url);
            if !is_known {
                fresh.push(url);
            }
        }
        if !fresh.is_empty() {
            tiers.push(fresh);
        }
    }
    tiers
}

/// The stored torrent read again, with the trackers and web seeds of a
/// `.torrent`; fetched metadata has none.
pub(crate) fn parse_stored(stored: &StoredMetainfo) -> Result<(Metainfo, Sources), MetainfoError> {
    match stored {
        StoredMetainfo::Torrent(bytes) => Metainfo::parse_with_sources(bytes),
        StoredMetainfo::Info(_) => Ok((stored.parse()?, Sources::default())),
    }
}
