//! Announcing to trackers (FEATURES F-2.10). The engine announces itself,
//! not the swarm library, so a torrent's tracker traffic follows the rules
//! every request of the engine does (ADR-0007), and hands the peers to the
//! swarm session.

use async_trait::async_trait;
use url::Url;

use crate::torrent::announce::{Announce, AnnounceReply, TrackerError};

/// Sends announces over HTTP(S) and UDP.
#[async_trait]
pub trait TrackerPort: Send + Sync {
    /// Announces to `tracker`, an `http`, `https`, or `udp` URL from a
    /// torrent or a magnet link. A tracker whose every address is on this
    /// computer or its network fails with `NotPublic` and is not contacted.
    /// The error never holds the URL.
    ///
    /// Name lookups run a few at a time for every torrent together, so the
    /// engine gives each torrent a fair share of the announces in flight,
    /// and one torrent's many trackers never hold every lookup. An announce
    /// ends at its own deadline on the clock, its lookup included: a lookup
    /// the system has not answered by then fails the announce as
    /// `Unreachable` and keeps its place until the system call returns.
    async fn announce(&self, tracker: &Url, announce: &Announce) -> Result<AnnounceReply, TrackerError>;
}
