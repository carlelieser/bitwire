//! Peer swarms, which do not fetch byte ranges from one source
//! (ARCHITECTURE §6.3, ADR-0004). A protocol adapter that joins one
//! returns a `SwarmPort` from `ProtocolPort::swarm`; storage, scheduling,
//! bandwidth, and trackers stay with the core.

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

/// Joins swarms. One session per job, and none while the job is neither
/// active nor seeding, so no swarm traffic happens otherwise (G7).
#[async_trait]
pub trait SwarmPort: Send + Sync {
    /// Joins the swarm for `job`; every byte is written and read through
    /// `storage`, in the job's parts and its part store. A job whose parts
    /// or priorities are not one per file of its torrent, or whose torrent
    /// does not carry its `info_hashes`, is refused with a `ProtocolError`
    /// that is never retried (`Retry::Fatal`, as [`SwarmJob::check`]
    /// gives it) before anything is joined.
    async fn join(
        &self,
        job: SwarmJob,
        storage: Arc<dyn StoragePort>,
    ) -> Result<Box<dyn SwarmSession>, ProtocolError>;

    /// The port peers reach this computer on, which the engine tells
    /// trackers; `None` while the swarm listens on none, and then nothing
    /// is announced. Never `Some(0)`.
    fn listen_port(&self) -> Option<u16> {
        None
    }
}

/// A job's place in its swarm, from join until `leave` or drop.
///
/// Dropping a session without `leave` stops all of its traffic and lets go
/// of `storage` before the drop returns, as `leave` does, without flushing.
///
/// A session uses DHT, PEX, and LSD only once allowed, by
/// `SwarmJob::is_discovery_allowed` or `allow_discovery`, and never for a
/// private torrent (BEP 27), known from `SwarmJob::torrent` or from the
/// `Metadata` it delivers: on a private `Metadata` it stops them at once
/// and closes every connection to a peer found through them, keeping those
/// given by `add_peers` and incoming ones.
#[async_trait]
pub trait SwarmSession: Send {
    /// What happened next. An active session sends `Stats` at least once a
    /// second on its clock, even when nothing changed.
    ///
    /// Cancel-safe: dropping the future before it completes loses nothing,
    /// and the next call reports what that one would have. `Metadata`,
    /// `PieceVerified`, `Finished`, and `StorageFailed` are never dropped
    /// or merged; `Stats` may be, the later one carrying the totals.
    async fn next_event(&mut self) -> SwarmEvent;

    /// The job's share of the download and upload buckets, in bytes per
    /// second, recomputed by the core every second (ARCHITECTURE §7.4).
    /// `None` is unlimited; `Some(0)` moves no payload that way at all.
    fn set_rates(&self, down: Option<u64>, up: Option<u64>);

    /// What each file of the torrent is worth fetching, in its order. A
    /// file the session holds no part for stays unfetched whatever its
    /// priority: the core joins again to give it one.
    fn set_file_priorities(&self, priorities: &[FilePriority]);

    /// Peers the engine found for the torrent: from its trackers, which it
    /// announces to itself, or a magnet link's `x.pe`. At most
    /// [`MAX_ADDED_PEERS`] are taken from one call; the rest are ignored,
    /// so the engine sends no more than that at once.
    fn add_peers(&self, peers: &[SocketAddr]);

    /// From now on the session may use DHT, PEX, and LSD, unless its
    /// torrent is private. One-way; the core calls it at most once.
    fn allow_discovery(&self);

    /// Leaves the swarm: stops every peer and DHT exchange for the job,
    /// flushes its parts and its part store, and lets go of `storage`. A
    /// flush that fails is returned: the core then fails the job and keeps
    /// the pieces it held before this session.
    async fn leave(self: Box<Self>) -> Result<(), StorageError>;
}

/// The most peers one `add_peers` call hands a session, four times the 50
/// a BEP 3 tracker answers with by default.
pub const MAX_ADDED_PEERS: usize = 200;

/// What a session needs to join, and to join again after leaving: the
/// resume state keeps the same.
#[derive(Clone)]
pub struct SwarmJob {
    pub job: JobId,
    pub info_hashes: InfoHashes,
    /// The torrent, when its metadata is known: its info dictionary's
    /// bytes and the v2 piece layers a `.torrent` gave. `None` joins only
    /// to fetch the info dictionary from peers (BEP 9): the session's
    /// first event is `Metadata`. It carries no trackers or web seeds.
    pub torrent: Option<Arc<Metainfo>>,
    /// The part of each file of the torrent, in its order; `None` for a
    /// file that is not written (padding, a link) or was skipped.
    pub parts: Vec<Option<PartHandle>>,
    /// Where bytes of written files without a part go when a piece they
    /// share with a file that has one is fetched, in slots its header names
    /// ([`SlotTable`](crate::torrent::SlotTable)). The core creates it
    /// with an empty header, flushed. A session reads it with
    /// [`SwarmJob::store_slots`] before its first slot, and fails with
    /// `Failed` and that `internal` refusal when it does not fit. A piece
    /// takes the next slot when first written, and the slot is named
    /// ([`SlotTable::take`](crate::torrent::SlotTable::take)), each write
    /// flushed, before any byte of the piece enters it; so a piece in
    /// flight never waits on another. Namings are serialized, one at a
    /// time and in slot order: the count rises by one, and is written only
    /// once the entry it takes in, and every lower one, is flushed. `None`
    /// only when every written file has a part.
    pub part_store: Option<PartHandle>,
    pub priorities: Vec<FilePriority>,
    /// The pieces verified before this session: every byte of each is on
    /// disk, in its file's part or the part store, padding aside.
    pub have: PieceSet,
    /// The starting rates, as `set_rates` takes them.
    pub down: Option<u64>,
    pub up: Option<u64>,
    /// Whether the session may use DHT, PEX, and LSD from its join, as
    /// `allow_discovery` lets it later.
    pub is_discovery_allowed: bool,
}

impl SwarmJob {
    /// The refusal `SwarmPort::join` gives a job that does not fit its
    /// torrent: parts or priorities not one per file (none without
    /// metadata), or a torrent that does not carry `info_hashes`. The core
    /// builds the job from its own record, so the refusal is `internal`.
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

/// Names the job and counts what it holds, never its bytes.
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

/// What a session reports.
#[derive(Clone, Debug, PartialEq)]
pub enum SwarmEvent {
    /// The info dictionary peers sent, as sent. The core checks it with
    /// `Metainfo::from_fetched_info` against the job's hashes, which
    /// refuses one of another torrent.
    Metadata(Bytes),
    /// A piece hashed right, and every byte of it is written; its bytes
    /// may not be durable yet.
    PieceVerified(u32),
    /// Pieces reported verified whose every byte a flush made durable,
    /// sent only once that flush has returned. The core records a piece verified only from
    /// this event ([`SwarmEvent::durable_pieces`]), so a crash between the
    /// hash and the flush costs a fetch, never a piece claimed whose bytes
    /// are gone.
    Durable {
        pieces: Vec<u32>,
    },
    /// A piece hashed wrong; its bytes are fetched again.
    PieceFailed(u32),
    Stats(SwarmStats),
    /// Every piece holding a byte of a file with a part is verified.
    Finished,
    /// The session cannot go on.
    Failed(ProtocolError),
    /// A write or read through the job's storage failed, so the session
    /// stopped; `NoSpace` pauses the job with `disk_full` as any job's.
    StorageFailed(StorageError),
}

impl SwarmEvent {
    /// The pieces this event lets the core record as verified: those of
    /// `Durable`, and none of any other event.
    pub fn durable_pieces(&self) -> &[u32] {
        match self {
            Self::Durable { pieces } => pieces,
            _ => &[],
        }
    }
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
