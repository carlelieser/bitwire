//! The engine announces itself, not the swarm library, so tracker traffic
//! follows the engine's request rules.

use async_trait::async_trait;
use url::Url;

use crate::torrent::announce::{Announce, AnnounceReply, TrackerError};

#[async_trait]
pub trait TrackerPort: Send + Sync {
    /// A tracker only on this computer or its network fails with `NotPublic`
    /// uncontacted. Lookups are shared fairly across torrents, so one torrent's
    /// many trackers never hold every lookup.
    async fn announce(&self, tracker: &Url, announce: &Announce) -> Result<AnnounceReply, TrackerError>;
}
