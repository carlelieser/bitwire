//! An engine whose only protocol is the fake swarm, for torrent jobs.

use std::sync::Arc;

use bw_app::{Engine, NewTorrent, Ports, TorrentSource};
use bw_core::api::add::OnDuplicate;
use bw_core::ports::JobRecord;
use bw_testkit::fakes::{FakeSwarm, FnvVerifier, MemoryState, RecordingSink};
use bw_testkit::torrent::{TorrentBuilder, Version};

use super::Setup;

pub struct SwarmFixture {
    pub engine: Engine,
    pub state: Arc<MemoryState>,
}

impl SwarmFixture {
    pub async fn start() -> Self {
        Self::start_with(Setup::default(), Arc::default()).await
    }

    /// An engine on `setup` over `swarm`, which may hold torrents already.
    pub async fn start_with(setup: Setup, swarm: Arc<FakeSwarm>) -> Self {
        let events = Arc::new(RecordingSink::default());
        let ports = Ports {
            plugins: Arc::new(bw_testkit::fakes::NoPlugins::default()),
            state: setup.state.clone(),
            storage: setup.storage.clone(),
            protocols: vec![swarm.clone()],
            clock: setup.clock,
            events: events.clone(),
            net_env: setup.net_env,
            verifiers: vec![Arc::new(FnvVerifier::default())],
            credentials: setup.credentials,
            random: Arc::new(bw_testkit::fakes::SeededRandom::default()),
        };
        let engine = Engine::start(ports, setup.settings, setup.layers)
            .await
            .expect("engine starts");
        Self {
            engine,
            state: setup.state,
        }
    }

    /// Holds every job of the default queue where it is.
    pub async fn hold_queue(&self) {
        let queue = self.engine.default_queue();
        self.engine.pause_queue(queue).await.expect("queue pauses");
    }

    /// Adds one torrent job from `source`; panics when it is refused.
    pub async fn add(&self, source: TorrentSource) -> JobRecord {
        self.add_new(NewTorrent::new(source)).await
    }

    pub async fn add_new(&self, new: NewTorrent) -> JobRecord {
        let added = self.engine.add_torrents(vec![new], OnDuplicate::Add).await;
        added.expect("torrent added").jobs.remove(0)
    }
}

/// A torrent of two files whose pieces straddle them, as `version` builds it.
pub fn two_files(version: Version) -> (TorrentBuilder, Vec<Vec<u8>>) {
    let first: Vec<u8> = (0..40_000).map(|index| (index % 251) as u8).collect();
    let second: Vec<u8> = (0..30_000).map(|index| (index % 241) as u8).collect();
    let builder = TorrentBuilder::new("album", version)
        .file(&["a.bin"], first.clone())
        .file(&["b.bin"], second.clone());
    (builder, vec![first, second])
}
