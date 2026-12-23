//! A deterministic swarm: torrents seeded from their contents, and
//! sessions that move one step per event, with no peers, sockets, clock,
//! or randomness. What each session was told is recorded for tests.

mod session;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use bw_core::ids::{AdapterId, JobId};
use bw_core::job::JobErrorKind;
use bw_core::locator::{Handles, Locator};
use bw_core::ports::{
    AdapterFailure, ByteStream, Probe, ProtocolError, ProtocolPort, Retry, StoragePort, SwarmJob, SwarmPort,
    SwarmSession,
};
use bw_core::request::{RangeRequest, RequestContext, RequestOptions, SourceRef};
use bw_core::torrent::{FilePriority, Metainfo};

use session::FakeSession;

/// How a seeded torrent's swarm behaves.
#[derive(Clone, Debug, Default)]
pub struct Script {
    /// Pieces whose first delivery hashes wrong.
    pub corrupt: Vec<u32>,
    /// The session fails after verifying this many pieces.
    pub fail_after: Option<u32>,
    /// Bytes uploaded per event once every selected piece is held, under
    /// the session's upload rate; 0 leaves a finished session waiting.
    pub upload_per_event: u64,
    pub peers: u32,
    pub seeds: u32,
    /// A session joined for metadata never gets it.
    pub withholds_metadata: bool,
}

pub(crate) struct Seeded {
    pub torrent: Arc<Metainfo>,
    /// Each file's bytes, in the torrent's order; empty for a file that
    /// is not written.
    pub files: Vec<Vec<u8>>,
    pub script: Script,
}

/// What the sessions of one job were told, for tests to read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Told {
    pub joins: usize,
    pub is_live: bool,
    pub rates: Vec<(Option<u64>, Option<u64>)>,
    pub priorities: Vec<Vec<FilePriority>>,
}

pub(crate) type Records = Arc<Mutex<HashMap<JobId, Told>>>;

/// Serves seeded torrents as `bittorrent`, to sessions of `SwarmPort`.
#[derive(Default)]
pub struct FakeSwarm {
    torrents: Mutex<HashMap<String, Arc<Seeded>>>,
    records: Records,
}

impl FakeSwarm {
    /// Seeds `torrent`, whose written files hold `contents` in order.
    /// Panics when the torrent does not parse or the contents do not fit.
    pub fn seed(&self, torrent: &[u8], contents: &[Vec<u8>], script: Script) -> Arc<Metainfo> {
        let torrent = Arc::new(Metainfo::parse(torrent).expect("a seeded torrent parses"));
        let files = files_of(&torrent, contents);
        let key = torrent.info_hashes().primary_hex();
        let seeded = Seeded {
            torrent: Arc::clone(&torrent),
            files,
            script,
        };
        self.torrents
            .lock()
            .expect("swarm lock")
            .insert(key, Arc::new(seeded));
        torrent
    }

    /// What the sessions of `job` were told so far.
    pub fn told(&self, job: JobId) -> Told {
        let records = self.records.lock().expect("swarm lock");
        records.get(&job).cloned().unwrap_or_default()
    }

    /// Whether any job has a session now.
    pub fn is_any_live(&self) -> bool {
        let records = self.records.lock().expect("swarm lock");
        records.values().any(|told| told.is_live)
    }

    fn seeded(&self, job: &SwarmJob) -> Option<Arc<Seeded>> {
        let torrents = self.torrents.lock().expect("swarm lock");
        torrents.get(&job.info_hashes.primary_hex()).cloned()
    }
}

fn files_of(torrent: &Metainfo, contents: &[Vec<u8>]) -> Vec<Vec<u8>> {
    let mut contents = contents.iter();
    let files = torrent.files().iter().map(|file| {
        if !file.is_written() {
            return Vec::new();
        }
        let content = contents.next().expect("contents for every written file");
        assert_eq!(
            content.len() as u64,
            file.size,
            "contents fit the torrent's files"
        );
        content.clone()
    });
    files.collect()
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
        let seeded = self.seeded(&job).ok_or_else(no_peers)?;
        Ok(Box::new(FakeSession::new(
            job,
            seeded,
            storage,
            Arc::clone(&self.records),
        )))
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
