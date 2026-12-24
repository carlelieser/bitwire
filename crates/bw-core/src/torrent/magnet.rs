//! Magnet links (BEP 9, BEP 53, BEP 52's `urn:btmh:`), read as untrusted
//! text: one v1 and one v2 hash at most, and every list bounded.

use std::fmt;
use std::net::SocketAddr;

use url::Url;

use super::info_hash::{InfoHashes, parse_v1, parse_v2};
use super::layout::clean_component;
use super::limits::{MAX_MAGNET_BYTES, MAX_MAGNET_PEERS};
use super::selection::SelectedFiles;
use super::trackers::{Origins, Trackers, add_web_seed};

/// Why text is not a magnet link the engine accepts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MagnetErrorKind {
    TooLong,
    NotAMagnet,
    /// No `xt` names a BitTorrent hash.
    MissingInfoHash,
    /// An `xt` names one in a form that is not a hash.
    InvalidInfoHash,
    /// Two `xt`s name different torrents.
    ConflictingInfoHashes,
}

// `TooLong`'s reason names the bound in words.
const _: () = assert!(MAX_MAGNET_BYTES == 64 * 1024);

impl MagnetErrorKind {
    pub fn reason(self) -> &'static str {
        match self {
            Self::TooLong => "the magnet link is longer than 64 KiB",
            Self::NotAMagnet => "not a magnet link",
            Self::MissingInfoHash => "the magnet link names no torrent",
            Self::InvalidInfoHash => "the magnet link's info hash is invalid",
            Self::ConflictingInfoHashes => "the magnet link names two different torrents",
        }
    }
}

impl fmt::Display for MagnetErrorKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.reason())
    }
}

impl std::error::Error for MagnetErrorKind {}

/// A checked magnet link. Its `Debug` names trackers and web seeds by
/// their origins and counts its peers, so a log line never holds a key
/// in a URL or where a person's peers are.
#[derive(Clone, PartialEq, Eq)]
pub struct Magnet {
    pub info_hashes: InfoHashes,
    /// `dn`, cleaned as a file name is.
    pub display_name: Option<String>,
    pub trackers: Trackers,
    pub web_seeds: Vec<String>,
    /// `x.pe` peers given as an IP address and port; a host name would
    /// need a lookup before the job runs, so it is left out.
    pub peers: Vec<SocketAddr>,
    /// `so` (BEP 53): the files to download; the first `so` is read, and
    /// one that is not indices and ranges within bounds selects nothing.
    pub selected_files: Option<SelectedFiles>,
    /// `xl`: the size the link says the torrent has.
    pub exact_length: Option<u64>,
}

impl fmt::Debug for Magnet {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Magnet")
            .field("info_hashes", &self.info_hashes)
            .field("display_name", &self.display_name)
            .field("trackers", &self.trackers)
            .field("web_seeds", &Origins(&self.web_seeds))
            .field("peers", &self.peers.len())
            .field("selected_files", &self.selected_files)
            .field("exact_length", &self.exact_length)
            .finish()
    }
}

#[derive(Default)]
struct Hashes {
    v1: Option<[u8; 20]>,
    v2: Option<[u8; 32]>,
}

impl Hashes {
    fn add(&mut self, topic: &str) -> Result<(), MagnetErrorKind> {
        if let Some(text) = topic.strip_prefix("urn:btih:") {
            let hash = parse_v1(text).ok_or(MagnetErrorKind::InvalidInfoHash)?;
            return keep(&mut self.v1, hash);
        }
        if let Some(text) = topic.strip_prefix("urn:btmh:") {
            let hash = parse_v2(text).ok_or(MagnetErrorKind::InvalidInfoHash)?;
            return keep(&mut self.v2, hash);
        }
        Ok(())
    }
}

fn keep<T: PartialEq>(slot: &mut Option<T>, hash: T) -> Result<(), MagnetErrorKind> {
    match slot {
        Some(known) if *known != hash => Err(MagnetErrorKind::ConflictingInfoHashes),
        _ => {
            *slot = Some(hash);
            Ok(())
        }
    }
}

/// Whether `key` is `name` or a numbered `name.1`, as BEP 9 allows.
fn is_key(key: &str, name: &str) -> bool {
    key.strip_prefix(name)
        .is_some_and(|rest| rest.is_empty() || rest.strip_prefix('.').is_some_and(is_digits))
}

fn is_digits(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
}

impl Magnet {
    pub fn parse(text: &str) -> Result<Self, MagnetErrorKind> {
        if text.len() > MAX_MAGNET_BYTES {
            return Err(MagnetErrorKind::TooLong);
        }
        let url = Url::parse(text.trim()).map_err(|_| MagnetErrorKind::NotAMagnet)?;
        if url.scheme() != "magnet" {
            return Err(MagnetErrorKind::NotAMagnet);
        }
        let mut hashes = Hashes::default();
        let mut details = Details::default();
        for (key, value) in url.query_pairs() {
            if is_key(&key, "xt") {
                hashes.add(&value)?;
            } else {
                details.read(&key, &value);
            }
        }
        let info_hashes = InfoHashes::new(hashes.v1, hashes.v2).ok_or(MagnetErrorKind::MissingInfoHash)?;
        Ok(Self {
            info_hashes,
            display_name: details.display_name,
            trackers: details.trackers,
            web_seeds: details.web_seeds,
            peers: details.peers,
            selected_files: details.selected_files,
            exact_length: details.exact_length,
        })
    }
}

/// Everything in a magnet link but its hashes.
#[derive(Default)]
struct Details {
    display_name: Option<String>,
    trackers: Trackers,
    web_seeds: Vec<String>,
    peers: Vec<SocketAddr>,
    selected_files: Option<SelectedFiles>,
    has_read_selection: bool,
    exact_length: Option<u64>,
}

impl Details {
    fn read(&mut self, key: &str, value: &str) {
        match key {
            "dn" => self.display_name = clean_component(value.as_bytes()),
            "xl" => self.exact_length = value.parse().ok(),
            "so" if !self.has_read_selection => {
                self.has_read_selection = true;
                self.selected_files = SelectedFiles::parse(value);
            }
            "x.pe" => self.add_peer(value),
            _ if is_key(key, "tr") => self.trackers.add(0, value.as_bytes()),
            _ if is_key(key, "ws") => add_web_seed(&mut self.web_seeds, value.as_bytes()),
            _ => {}
        }
    }

    fn add_peer(&mut self, value: &str) {
        let Ok(peer) = value.parse::<SocketAddr>() else {
            return;
        };
        if self.peers.len() < MAX_MAGNET_PEERS && !self.peers.contains(&peer) {
            self.peers.push(peer);
        }
    }
}
