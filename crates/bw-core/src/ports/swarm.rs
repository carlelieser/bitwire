//! Peer swarms, which do not fetch byte ranges from one source
//! (ARCHITECTURE §6.3, ADR-0004). A protocol adapter that joins one
//! returns a `SwarmPort` from `ProtocolPort::swarm`; storage, scheduling,
//! and bandwidth stay with the core.

use std::net::SocketAddr;
use std::sync::Arc;

use async_trait::async_trait;

use super::{ProtocolError, StorageError, StoragePort};
use crate::ids::JobId;
use crate::path::PartHandle;
use crate::torrent::{FilePriority, InfoHashes, Metainfo, PieceSet, Trackers};

/// Joins swarms. One session per job, and none while the job is neither
/// active nor seeding, so no swarm traffic happens otherwise (G7).
#[async_trait]
pub trait SwarmPort: Send + Sync {
    /// Joins the swarm for `job`; every byte is written and read through
    /// `storage`, in the job's parts.
    async fn join(
        &self,
        job: SwarmJob,
        storage: Arc<dyn StoragePort>,
    ) -> Result<Box<dyn SwarmSession>, ProtocolError>;
}

/// A job's place in its swarm, from join until `leave`.
#[async_trait]
pub trait SwarmSession: Send {
    /// What happened next. A session with nothing to report waits.
    async fn next_event(&mut self) -> SwarmEvent;

    /// The job's share of the download and upload buckets, in bytes per
    /// second, recomputed by the core every second (ARCHITECTURE §7.4);
    /// `None` is unlimited.
    fn set_rates(&self, down: Option<u64>, up: Option<u64>);

    /// What each file of the torrent is worth fetching, in its order. A
    /// file the session holds no part for stays unfetched whatever its
    /// priority: the core joins again to give it one.
    fn set_file_priorities(&self, priorities: &[FilePriority]);

    /// Leaves the swarm: stops every peer, tracker, and DHT exchange for
    /// the job, and flushes and lets go of its parts.
    async fn leave(self: Box<Self>);
}

/// What a session needs to join.
#[derive(Clone, Debug)]
pub struct SwarmJob {
    pub job: JobId,
    pub info_hashes: InfoHashes,
    /// The torrent, when its metadata is known. `None` joins only to fetch
    /// it from peers (BEP 9): the session's first event is `Metadata`.
    pub torrent: Option<Arc<Metainfo>>,
    /// Where to announce: the torrent's trackers and a magnet link's.
    pub trackers: Trackers,
    /// Peers a magnet link named (`x.pe`).
    pub peers: Vec<SocketAddr>,
    /// The part of each file of the torrent, in its order; `None` for a
    /// file that is not written (padding, a link) or was skipped.
    pub parts: Vec<Option<PartHandle>>,
    pub priorities: Vec<FilePriority>,
    /// The pieces verified on disk before this session.
    pub have: PieceSet,
    /// The starting rates, as `set_rates` takes them.
    pub down: Option<u64>,
    pub up: Option<u64>,
}

/// What a session reports.
#[derive(Clone, Debug, PartialEq)]
pub enum SwarmEvent {
    /// The torrent's metadata, fetched from peers and checked against the
    /// job's info hashes.
    Metadata(Arc<Metainfo>),
    /// A piece hashed right and is on disk.
    PieceVerified(u32),
    /// A piece hashed wrong; its bytes are fetched again.
    PieceFailed(u32),
    Stats(SwarmStats),
    /// Every piece of every selected file is verified.
    Finished,
    /// The session cannot go on.
    Failed(ProtocolError),
    /// A write or read through the job's storage failed, so the session
    /// stopped; `NoSpace` pauses the job with `disk_full` as any job's.
    StorageFailed(StorageError),
}

/// Counts since the session joined, and what it is doing now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SwarmStats {
    /// Payload bytes received and sent; protocol overhead is not counted.
    pub downloaded: u64,
    pub uploaded: u64,
    /// Bytes per second, as the session measures them.
    pub download_rate: u64,
    pub upload_rate: u64,
    /// Peers connected now, and how many of them have every piece.
    pub peers: u32,
    pub seeds: u32,
}
