//! A deterministic swarm, with no sockets or randomness.

mod contents;
mod fetch;
mod serve;
mod session;
mod store;

use std::collections::{HashMap, VecDeque};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use async_trait::async_trait;
use bw_core::ids::{AdapterId, JobId};
use bw_core::job::JobErrorKind;
use bw_core::locator::{Handles, Locator};
use bw_core::ports::{
    AdapterFailure, ByteStream, ClockPort, Probe, ProtocolError, ProtocolPort, Retry, StoragePort, SwarmJob,
    SwarmPort, SwarmSession,
};
use bw_core::request::{RangeRequest, RequestContext, RequestOptions, SourceRef};
use bw_core::time::Timestamp;
use bw_core::torrent::{FilePriority, InfoHashes, Metainfo};

use super::FakeClock;
use crate::contract::swarm::Leecher;
use session::FakeSession;

#[derive(Clone, Debug, Default)]
pub struct Script {
    pub corrupt: Vec<u32>,
    pub fail_after: Option<u32>,
    /// Bytes uploaded per event once every selected piece is held, under
    /// the session's upload rate; 0 leaves a finished session waiting.
    pub upload_per_event: u64,
    pub peers: u32,
    pub seeds: u32,
    pub withholds_metadata: bool,
    /// A session joined for metadata gets an info dictionary of another
    /// torrent, as a lying peer sends.
    pub sends_wrong_metadata: bool,
    pub naming: SlotNaming,
    /// Pieces whose peers stop sending once the first span is written:
    /// the fetch is left unfinished, holding its slot, while others go on,
    /// and the session never finishes.
    pub stalls: Vec<u32>,
    /// A session reports each piece durable before it reports it
    /// verified: the fault of a broken adapter, which the contract suite
    /// must refuse.
    pub reports_durable_first: bool,
    /// A session reports each piece failed right after it reports it
    /// verified: a fault the contract suite must refuse.
    pub fails_after_verified: bool,
    /// A session writes none of a piece's bytes that go to the part store,
    /// yet reports the piece verified and durable: a fault the contract
    /// suite must refuse.
    pub skips_store_writes: bool,
}

/// When a session names a part store slot. Only `InOrder` keeps §7.5's
/// order; the others are the faults of a broken adapter, which the
/// contract suite must refuse.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SlotNaming {
    /// When the piece is first written, before any of its bytes.
    #[default]
    InOrder,
    /// Halfway through writing the slot's bytes, then the rest.
    MidSlot,
    /// In order, then again once every byte is written.
    Twice,
    /// The count first, before the entry it takes in, then the entry and
    /// the count again in order.
    CountAhead,
}

pub(crate) struct Seeded {
    pub torrent: Arc<Metainfo>,
    pub files: Vec<Vec<u8>>,
    pub script: Script,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Told {
    pub joins: usize,
    pub is_live: bool,
    pub rates: Vec<(Option<u64>, Option<u64>)>,
    pub priorities: Vec<Vec<FilePriority>>,
    pub peers: Vec<SocketAddr>,
    pub has_discovered: bool,
    pub is_discovering: bool,
}

#[derive(Default)]
pub(crate) struct Shared {
    pub told: HashMap<JobId, Told>,
    pub requests: HashMap<JobId, VecDeque<u32>>,
    pub received: HashMap<(JobId, u32), Vec<u8>>,
}

pub(crate) type Records = Arc<Mutex<Shared>>;

pub(crate) fn lock(records: &Records) -> MutexGuard<'_, Shared> {
    records.lock().expect("swarm lock")
}

pub struct FakeSwarm {
    torrents: Mutex<Vec<Arc<Seeded>>>,
    records: Records,
    is_deaf: AtomicBool,
    clock: Arc<dyn ClockPort>,
}

impl Default for FakeSwarm {
    fn default() -> Self {
        Self::with_clock(Arc::new(FakeClock::new(Timestamp(0))))
    }
}

impl FakeSwarm {
    pub const PEER: SocketAddr = SocketAddr::new(std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST), 6881);

    pub const LISTEN_PORT: u16 = 51_413;

    pub fn set_listening(&self, is_listening: bool) {
        self.is_deaf.store(!is_listening, Ordering::SeqCst);
    }

    pub fn with_clock(clock: Arc<dyn ClockPort>) -> Self {
        Self {
            torrents: Mutex::default(),
            records: Records::default(),
            is_deaf: AtomicBool::new(false),
            clock,
        }
    }

    pub const STATS_EVERY: Duration = Duration::from_secs(1);

    /// Panics when the torrent does not parse, or the contents do not fit
    /// its files or hash to its pieces.
    pub fn seed(&self, torrent: &[u8], contents: &[Vec<u8>], script: Script) -> Arc<Metainfo> {
        let torrent = Arc::new(Metainfo::parse(torrent).expect("a seeded torrent parses"));
        let files = contents::files_of(&torrent, contents);
        let seeded = Seeded {
            torrent: Arc::clone(&torrent),
            files,
            script,
        };
        self.torrents.lock().expect("swarm lock").push(Arc::new(seeded));
        torrent
    }

    pub fn told(&self, job: JobId) -> Told {
        lock(&self.records).told.get(&job).cloned().unwrap_or_default()
    }

    pub fn is_any_live(&self) -> bool {
        lock(&self.records).told.values().any(|told| told.is_live)
    }

    /// The seeded torrent that carries every hash `named` has, as a swarm
    /// answers a v1 link to a hybrid torrent.
    fn seeded(&self, named: &InfoHashes) -> Option<Arc<Seeded>> {
        let torrents = self.torrents.lock().expect("swarm lock");
        let found = torrents
            .iter()
            .find(|seeded| seeded.torrent.info_hashes().is_same_torrent(named));
        found.cloned()
    }
}

impl Leecher for FakeSwarm {
    fn request(&self, job: JobId, piece: u32) {
        lock(&self.records)
            .requests
            .entry(job)
            .or_default()
            .push_back(piece);
    }

    fn received(&self, job: JobId, piece: u32) -> Option<Vec<u8>> {
        lock(&self.records).received.get(&(job, piece)).cloned()
    }
}

fn no_peers() -> ProtocolError {
    AdapterFailure::new(
        JobErrorKind::NoSource,
        Retry::Transient,
        "no peers have the torrent",
    )
    .into()
}

#[async_trait]
impl SwarmPort for FakeSwarm {
    async fn join(
        &self,
        job: SwarmJob,
        storage: Arc<dyn StoragePort>,
    ) -> Result<Box<dyn SwarmSession>, ProtocolError> {
        job.check()?;
        let seeded = self.seeded(&job.info_hashes).ok_or_else(no_peers)?;
        let context = session::Context {
            seeded,
            storage,
            records: Arc::clone(&self.records),
            clock: Arc::clone(&self.clock),
        };
        Ok(Box::new(FakeSession::new(job, context)))
    }

    fn listen_port(&self) -> Option<u16> {
        let is_listening = !self.is_deaf.load(Ordering::SeqCst);
        is_listening.then_some(Self::LISTEN_PORT)
    }
}

#[async_trait]
impl ProtocolPort for FakeSwarm {
    fn id(&self) -> AdapterId {
        AdapterId::new("bittorrent")
    }

    fn handles(&self, locator: &Locator) -> Handles {
        match locator {
            Locator::Magnet(_) => Handles::Scheme,
            _ => Handles::No,
        }
    }

    fn swarm(&self) -> Option<&dyn SwarmPort> {
        Some(self)
    }

    async fn probe(
        &self,
        _: &SourceRef,
        _: &RequestContext,
        _: RequestOptions,
    ) -> Result<Probe, ProtocolError> {
        Err(no_peers())
    }

    async fn open(&self, _: RangeRequest) -> Result<Box<dyn ByteStream>, ProtocolError> {
        Err(no_peers())
    }
}
