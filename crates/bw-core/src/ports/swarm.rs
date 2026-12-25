//! Storage, scheduling, bandwidth, and trackers stay with the core.

mod store;

pub use store::StoreSlots;

use std::fmt;
use std::net::SocketAddr;
use std::sync::Arc;

use async_trait::async_trait;
use bytes::Bytes;

use super::{AdapterFailure, ProtocolError, Retry, StorageError, StoragePort};
use crate::ids::JobId;
use crate::job::JobErrorKind;
use crate::path::PartHandle;
use crate::torrent::{FilePriority, InfoHashes, Metainfo, PieceSet};

/// One session per job, none unless it is active or seeding, so no swarm
/// traffic happens otherwise.
#[async_trait]
pub trait SwarmPort: Send + Sync {
    /// A job that does not fit its torrent is refused, never retried, before
    /// anything is joined.
    async fn join(
        &self,
        job: SwarmJob,
        storage: Arc<dyn StoragePort>,
    ) -> Result<Box<dyn SwarmSession>, ProtocolError>;

    /// `None` while listening on none, and then nothing is announced.
    fn listen_port(&self) -> Option<u16> {
        None
    }
}

/// Dropping without `leave` stops all traffic and lets go of `storage`, without
/// flushing. DHT, PEX, and LSD run only once allowed, never for a private
/// torrent (BEP 27).
#[async_trait]
pub trait SwarmSession: Send {
    /// Cancel-safe: dropping the future loses nothing. Only `Stats` may be merged.
    async fn next_event(&mut self) -> SwarmEvent;

    /// `Some(0)` moves no payload that way at all.
    fn set_rates(&self, down: Option<u64>, up: Option<u64>);

    /// A file without a part stays unfetched whatever its priority.
    fn set_file_priorities(&self, priorities: &[FilePriority]);

    /// At most [`MAX_ADDED_PEERS`] per call are taken.
    fn add_peers(&self, peers: &[SocketAddr]);

    /// One-way; the core calls it at most once.
    fn allow_discovery(&self);

    /// A failed flush is returned: the core fails the job and keeps the pieces
    /// it held before.
    async fn leave(self: Box<Self>) -> Result<(), StorageError>;
}

/// Four times the 50 a BEP 3 tracker answers with by default.
pub const MAX_ADDED_PEERS: usize = 200;

#[derive(Clone)]
pub struct SwarmJob {
    pub job: JobId,
    pub info_hashes: InfoHashes,
    /// `None` fetches the info dictionary from peers first (BEP 9).
    pub torrent: Option<Arc<Metainfo>>,
    pub parts: Vec<Option<PartHandle>>,
    /// Each slot is named and flushed before any byte of its piece enters, so a
    /// crash never leaves bytes in an unnamed slot.
    pub part_store: Option<PartHandle>,
    pub priorities: Vec<FilePriority>,
    pub have: PieceSet,
    pub down: Option<u64>,
    pub up: Option<u64>,
    pub is_discovery_allowed: bool,
}

impl SwarmJob {
    /// The job is built from the engine's own record, so a refusal is `internal`.
    pub fn check(&self) -> Result<(), ProtocolError> {
        let files = self.torrent.as_ref().map_or(0, |torrent| torrent.files().len());
        let is_counted = self.parts.len() == files && self.priorities.len() == files;
        let is_named = self
            .torrent
            .as_ref()
            .is_none_or(|torrent| torrent.info_hashes().is_same_torrent(&self.info_hashes));
        if is_counted && is_named {
            return Ok(());
        }
        let failure = AdapterFailure::new(
            JobErrorKind::Internal,
            Retry::Fatal,
            "the swarm job does not fit its torrent",
        );
        Err(failure.into())
    }
}

impl fmt::Debug for SwarmJob {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("SwarmJob")
            .field("job", &self.job)
            .field("info_hashes", &self.info_hashes)
            .field("torrent", &self.torrent)
            .field("parts", &self.parts.iter().flatten().count())
            .field("has_part_store", &self.part_store.is_some())
            .field("have", &self.have.count())
            .field("down", &self.down)
            .field("up", &self.up)
            .field("is_discovery_allowed", &self.is_discovery_allowed)
            .finish_non_exhaustive()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum SwarmEvent {
    Metadata(Bytes),
    /// Its bytes may not be durable yet.
    PieceVerified(u32),
    /// Sent once a flush returned. Only these count as verified, so a crash
    /// costs a fetch, never a piece whose bytes are gone.
    Durable {
        pieces: Vec<u32>,
    },
    PieceFailed(u32),
    Stats(SwarmStats),
    Finished,
    Failed(ProtocolError),
    StorageFailed(StorageError),
}

impl SwarmEvent {
    pub fn durable_pieces(&self) -> &[u32] {
        match self {
            Self::Durable { pieces } => pieces,
            _ => &[],
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SwarmStats {
    /// Protocol overhead is not counted.
    pub downloaded: u64,
    pub uploaded: u64,
    pub download_rate: u64,
    pub upload_rate: u64,
    pub peers: u32,
    pub seeds: u32,
}
