//! `SwarmPort`: what every swarm adapter must do, checked through the port
//! alone (ARCHITECTURE §6.3). Sessions fetch every piece into the parts
//! they are given and nothing else; a piece shared with a skipped file
//! keeps that file's bytes in the part store, from where the file takes
//! them once selected and a peer is served them; metadata, partial and
//! repeated joins, zero rates, a full disk, a dropped `next_event`, and
//! `leave` or drop behave as the port says. Every wait is bounded by a
//! count of events, so a broken adapter fails instead of hanging.

mod basics;
mod checks;
mod limits;
mod naming;
mod rules;
mod store;

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use bw_core::ids::JobId;
use bw_core::path::{PartHandle, TargetPath};
use bw_core::ports::{Preallocate, StoragePort, SwarmEvent, SwarmJob, SwarmPort, SwarmSession};
use bw_core::torrent::{FilePriority, Metainfo, PartStoreLayout, PieceSet, SlotTable};
use bytes::Bytes;

use crate::fakes::WatchedStorage;

/// A torrent the swarm can fetch, and where its files go.
pub struct Fixture {
    pub torrent: Arc<Metainfo>,
    /// The bytes of each written file, in the torrent's order.
    pub contents: Vec<Vec<u8>>,
    pub storage: Arc<dyn StoragePort>,
    /// An existing, empty, absolute folder of `storage`.
    pub folder: PathBuf,
    /// Where the swarm's seeds listen, given to every session's `add_peers`.
    pub peers: Vec<SocketAddr>,
}

/// Another peer of the swarm, run by the fixture, that asks sessions for
/// pieces and keeps what they send.
pub trait Leecher: Send + Sync {
    /// Asks the session of `job` for `piece`.
    fn request(&self, job: JobId, piece: u32);
    /// The bytes the session of `job` sent for `piece`, once it has.
    fn received(&self, job: JobId, piece: u32) -> Option<Vec<u8>>;
}

/// At most this many `Stats` come before the event a check waits for: an
/// active session sends one each second at least, so a check fails within
/// 30 seconds of the session's clock instead of hanging.
const MAX_STATS: usize = 30;

pub async fn run(port: &dyn SwarmPort, leecher: &dyn Leecher, fixture: &Fixture) {
    let suite = Suite {
        port,
        leecher,
        fixture,
    };
    basics::run(&suite).await;
    store::run(&suite).await;
    limits::run(&suite).await;
    rules::run(&suite).await;
}

struct Suite<'a> {
    port: &'a dyn SwarmPort,
    leecher: &'a dyn Leecher,
    fixture: &'a Fixture,
}

/// One check's job: its own id, parts, and watched storage.
struct Trial<'a> {
    suite: &'a Suite<'a>,
    number: u64,
    job: JobId,
    storage: Arc<WatchedStorage>,
}

impl<'a> Suite<'a> {
    fn trial(&'a self, number: u64) -> Trial<'a> {
        Trial {
            suite: self,
            number,
            job: JobId::from_parts(number, 1),
            storage: WatchedStorage::new(Arc::clone(&self.fixture.storage)),
        }
    }

    fn torrent(&self) -> &Metainfo {
        &self.fixture.torrent
    }

    fn piece_count(&self) -> u32 {
        u32::try_from(self.torrent().piece_count()).expect("bounded piece count")
    }
}

impl Trial<'_> {
    /// A part for each written file but `skipped`.
    async fn parts(&self, skipped: &[usize]) -> Vec<Option<PartHandle>> {
        let mut parts = Vec::new();
        for (index, file) in self.suite.torrent().files().iter().enumerate() {
            let is_wanted = file.is_written() && !skipped.contains(&index);
            parts.push(match is_wanted {
                true => Some(self.prepare(&format!("{index}"), file.size).await),
                false => None,
            });
        }
        parts
    }

    async fn prepare(&self, name: &str, size: u64) -> PartHandle {
        let file = format!("swarm-{}-{name}", self.number);
        let target = TargetPath::new(self.suite.fixture.folder.join(file)).expect("an absolute folder");
        let prepared = self.storage.prepare(&target, Some(size), Preallocate::None);
        prepared.await.expect("prepare")
    }

    /// A new part store, which starts with its header as the core writes it.
    async fn part_store(&self) -> PartHandle {
        let store = self.prepare("store", 0).await;
        let header = SlotTable::new(PartStoreLayout::of(self.suite.torrent())).header();
        let storage = &self.suite.fixture.storage;
        let written = storage.write_at(&store, 0, Bytes::from(header)).await;
        written.expect("write the part store's header");
        storage
            .flush(&store)
            .await
            .expect("flush the part store's header");
        store
    }

    fn job(&self, parts: &[Option<PartHandle>], part_store: Option<PartHandle>, have: PieceSet) -> SwarmJob {
        let torrent = self.suite.torrent();
        let priorities = parts
            .iter()
            .map(|part| match part {
                Some(_) => FilePriority::Normal,
                None => FilePriority::Skip,
            })
            .collect();
        SwarmJob {
            job: self.job,
            info_hashes: torrent.info_hashes(),
            torrent: Some(Arc::clone(&self.suite.fixture.torrent)),
            parts: parts.to_vec(),
            part_store,
            priorities,
            have,
            down: None,
            up: None,
            is_discovery_allowed: true,
        }
    }

    /// Joins with the watched storage and gives the session the swarm's peers.
    async fn join(&self, job: SwarmJob) -> Box<dyn SwarmSession> {
        let storage = Arc::clone(&self.storage) as Arc<dyn StoragePort>;
        let joined = self.suite.port.join(job, storage).await;
        let session = joined.unwrap_or_else(|error| panic!("join failed: {error}"));
        session.add_peers(&self.suite.fixture.peers);
        session
    }
}

/// The next event that is not `Stats`, which a check names as what it
/// waits for.
async fn next(session: &mut dyn SwarmSession, awaited: &str) -> SwarmEvent {
    for _ in 0..MAX_STATS {
        match session.next_event().await {
            SwarmEvent::Stats(_) => {}
            event => return event,
        }
    }
    panic!("no {awaited} after {MAX_STATS} Stats");
}

/// The pieces verified until `Finished`. A piece may fail and come again,
/// but not without end.
async fn fetch_all(session: &mut dyn SwarmSession, count: u32) -> PieceSet {
    let mut verified = PieceSet::empty(count);
    for _ in 0..=4 * count {
        match next(session, "a piece or Finished").await {
            SwarmEvent::PieceVerified(piece) => {
                assert!(verified.insert(piece), "piece {piece} verified twice")
            }
            SwarmEvent::PieceFailed(_) => {}
            SwarmEvent::Finished => return verified,
            other => panic!("unexpected event while fetching: {other:?}"),
        }
    }
    panic!("no Finished after {} pieces", verified.count());
}
