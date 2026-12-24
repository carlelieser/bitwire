//! Announcing a torrent to its trackers (FEATURES F-2.10): what the engine
//! sends, over HTTP (BEP 3, BEP 23) or UDP (BEP 15), and what it keeps of
//! the reply. A tracker is untrusted: its reply is bounded, its peers are
//! filtered, and its text is cleaned before anyone sees it.

mod address;
pub mod http;
pub mod udp;

use std::fmt;
use std::net::SocketAddr;
use std::time::Duration;

pub use address::{MIN_PEER_PORT, is_peer_address};

/// The most peers kept from one reply; the rest are dropped.
pub const MAX_PEERS_PER_REPLY: usize = 200;

/// The largest reply body read from an HTTP tracker.
pub const MAX_REPLY_BYTES: usize = 256 * 1024;

/// The longest tracker message (a failure reason or a warning) kept.
pub const MAX_MESSAGE_CHARS: usize = 200;

/// The longest tracker id kept; a longer one is not sent back.
pub const MAX_TRACKER_ID_BYTES: usize = 64;

/// The shortest announce interval kept from a reply, so a tracker cannot
/// make the engine announce in a loop: libtorrent's documented
/// `min_announce_interval`, five minutes.
pub const MIN_INTERVAL: Duration = Duration::from_secs(300);

/// The longest announce interval kept from a reply, so a tracker cannot
/// stop announces for good: a day, loose enough never to override an
/// ordinary one, as BEP 3 and the clients checked (libtorrent,
/// Transmission) document no ceiling.
pub const MAX_INTERVAL: Duration = Duration::from_secs(86_400);

/// What a torrent of unknown size (a magnet link without its metadata)
/// says it has left: one block, so trackers count it as downloading.
pub const UNKNOWN_LEFT: u64 = 16 * 1024;

/// Why this announce is sent (BEP 3 `event`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AnnounceEvent {
    /// A scheduled announce, which sends no event.
    Regular,
    Started,
    Completed,
    Stopped,
}

/// One announce of one swarm to one tracker.
#[derive(Clone, PartialEq, Eq)]
pub struct Announce {
    /// The v1 hash, or the v2 hash cut to its first 20 bytes (BEP 52).
    pub info_hash: [u8; 20],
    pub peer_id: [u8; 20],
    /// The port peers reach this client on.
    pub port: u16,
    pub uploaded: u64,
    pub downloaded: u64,
    pub left: u64,
    pub event: AnnounceEvent,
    /// How many peers to ask for.
    pub wanted: u32,
    /// Stays the same over the session, so a tracker can tell this client
    /// from another behind the same address.
    pub key: u32,
    /// What the tracker asked to be sent back, from its last reply.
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

/// What a tracker answered, bounded and cleaned.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AnnounceReply {
    /// When to announce next, from [`MIN_INTERVAL`] to [`MAX_INTERVAL`],
    /// and never sooner than `min_interval`.
    pub interval: Duration,
    /// Never announce sooner than this, when the tracker says; within the
    /// same bounds.
    pub min_interval: Option<Duration>,
    /// At most [`MAX_PEERS_PER_REPLY`], each a usable peer address.
    pub peers: Vec<SocketAddr>,
    pub seeders: Option<u32>,
    pub leechers: Option<u32>,
    pub tracker_id: Option<String>,
    /// A message the tracker sent with a reply that still counts.
    pub warning: Option<String>,
}

/// Why an announce got no reply to use.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TrackerErrorKind {
    /// The tracker answered with a failure reason (BEP 3) or an error
    /// (BEP 15); the message is the tracker's, cleaned.
    Refused,
    /// No answer: the name did not resolve, the connection failed, or the
    /// tracker sent nothing in time.
    Unreachable,
    /// Every address of the tracker is on this computer or its network,
    /// which a torrent may not make the engine reach.
    NotPublic,
    /// The answer was not a reply: bad bencode, a wrong transaction, a
    /// missing interval, or too large.
    Malformed,
    /// Not an `http`, `https`, or `udp` URL.
    Unsupported,
}

impl TrackerErrorKind {
    /// The wire name.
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

/// The tracker's text as it may be shown, through the one rule for text
/// from someone else ([`crate::text::shown_within`]), at most
/// [`MAX_MESSAGE_CHARS`].
pub(crate) fn message(raw: &[u8]) -> String {
    crate::text::shown_within(&String::from_utf8_lossy(raw), MAX_MESSAGE_CHARS)
}

/// `seconds` held within [`MIN_INTERVAL`] and [`MAX_INTERVAL`].
pub(crate) fn interval(seconds: u64) -> Duration {
    Duration::from_secs(seconds).clamp(MIN_INTERVAL, MAX_INTERVAL)
}

/// How many peers to ask for: `wanted`, at most [`MAX_PEERS_PER_REPLY`],
/// so an answering tracker's reply fits what is read of it.
pub(crate) fn asked(wanted: u32) -> u32 {
    wanted.min(u32::try_from(MAX_PEERS_PER_REPLY).unwrap_or(u32::MAX))
}

/// Keeps the first [`MAX_PEERS_PER_REPLY`] peers that may be dialed
/// ([`is_peer_address`]), without repeats: a tracker's, and a magnet
/// link's `x.pe` before the swarm gets them.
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
