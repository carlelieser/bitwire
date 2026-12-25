//! A tracker is untrusted: its reply is bounded, its peers filtered and its text cleaned.

mod address;
pub mod http;
pub mod udp;

use std::fmt;
use std::net::SocketAddr;
use std::time::Duration;

pub use address::{MIN_PEER_PORT, is_peer_address};

pub const MAX_PEERS_PER_REPLY: usize = 200;

pub const MAX_REPLY_BYTES: usize = 256 * 1024;

pub const MAX_MESSAGE_CHARS: usize = 200;

pub const MAX_TRACKER_ID_BYTES: usize = 64;

/// So a tracker cannot make the engine announce in a loop (libtorrent's `min_announce_interval`).
pub const MIN_INTERVAL: Duration = Duration::from_secs(300);

/// So a tracker cannot stop announces for good; loose, as BEP 3 sets no ceiling.
pub const MAX_INTERVAL: Duration = Duration::from_secs(86_400);

/// One block, so trackers count a magnet without metadata as downloading.
pub const UNKNOWN_LEFT: u64 = 16 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AnnounceEvent {
    Regular,
    Started,
    Completed,
    Stopped,
}

#[derive(Clone, PartialEq, Eq)]
pub struct Announce {
    /// The v1 hash, or the v2 hash cut to its first 20 bytes (BEP 52).
    pub info_hash: [u8; 20],
    pub peer_id: [u8; 20],
    pub port: u16,
    pub uploaded: u64,
    pub downloaded: u64,
    pub left: u64,
    pub event: AnnounceEvent,
    pub wanted: u32,
    /// Stays the same over the session, so a tracker can tell this client
    /// from another behind the same address.
    pub key: u32,
    pub tracker_id: Option<String>,
}

impl fmt::Debug for Announce {
    /// Leaves out the peer id and key, which identify this client.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Announce")
            .field("port", &self.port)
            .field("uploaded", &self.uploaded)
            .field("downloaded", &self.downloaded)
            .field("left", &self.left)
            .field("event", &self.event)
            .field("wanted", &self.wanted)
            .finish_non_exhaustive()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AnnounceReply {
    pub interval: Duration,
    pub min_interval: Option<Duration>,
    pub peers: Vec<SocketAddr>,
    pub seeders: Option<u32>,
    pub leechers: Option<u32>,
    pub tracker_id: Option<String>,
    pub warning: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TrackerErrorKind {
    Refused,
    Unreachable,
    NotPublic,
    Malformed,
    Unsupported,
}

impl TrackerErrorKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Refused => "refused",
            Self::Unreachable => "unreachable",
            Self::NotPublic => "not_public",
            Self::Malformed => "malformed",
            Self::Unsupported => "unsupported",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrackerError {
    pub kind: TrackerErrorKind,
    /// The reason alone; it never holds the tracker's URL, whose path or
    /// query may be a private tracker's passkey.
    pub message: String,
}

impl TrackerError {
    pub fn new(kind: TrackerErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }

    pub(crate) fn malformed(message: impl Into<String>) -> Self {
        Self::new(TrackerErrorKind::Malformed, message)
    }
}

impl fmt::Display for TrackerError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}: {}", self.kind.name(), self.message)
    }
}

impl std::error::Error for TrackerError {}

pub(crate) fn message(raw: &[u8]) -> String {
    crate::text::shown_within(&String::from_utf8_lossy(raw), MAX_MESSAGE_CHARS)
}

pub(crate) fn interval(seconds: u64) -> Duration {
    Duration::from_secs(seconds).clamp(MIN_INTERVAL, MAX_INTERVAL)
}

/// Capped so an answering tracker's reply fits what is read of it.
pub(crate) fn asked(wanted: u32) -> u32 {
    wanted.min(u32::try_from(MAX_PEERS_PER_REPLY).unwrap_or(u32::MAX))
}

pub fn keep_peers(found: impl IntoIterator<Item = SocketAddr>) -> Vec<SocketAddr> {
    let mut peers: Vec<SocketAddr> = Vec::new();
    for peer in found.into_iter().filter(is_peer_address) {
        if peers.len() == MAX_PEERS_PER_REPLY {
            break;
        }
        if !peers.contains(&peer) {
            peers.push(peer);
        }
    }
    peers
}
