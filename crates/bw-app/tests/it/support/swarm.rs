use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use bw_app::{AddJob, Engine, NewJob, NewTorrent, Ports, Settings, TorrentSource};
use bw_core::api::add::OnDuplicate;
use bw_core::ids::JobId;
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::ports::{JobRecord, ProtocolPort, StoragePort};
use bw_testkit::fakes::{
    FakeSwarm, FakeTracker, FnvVerifier, MemoryState, MemoryStorage, RecordingSink, Script,
};
use bw_testkit::torrent::{TorrentBuilder, Version};

use super::{GatedProtocol, Setup, URL, Watch, folder, settings};

const MOST_CHANGES: usize = 5_000;

struct Protocols {
    swarm: Option<Arc<FakeSwarm>>,
    tracker: Arc<FakeTracker>,
    others: Vec<Arc<dyn ProtocolPort>>,
}

pub struct SwarmFixture {
    pub engine: Engine,
    pub state: Arc<MemoryState>,
    pub storage: Arc<MemoryStorage>,
    pub swarm: Arc<FakeSwarm>,
    pub tracker: Arc<FakeTracker>,
    pub events: Arc<RecordingSink>,
    woke: tokio::sync::watch::Receiver<u64>,
}

impl SwarmFixture {
    pub async fn start() -> Self {
        Self::start_with(Setup::default(), None).await
    }

    pub async fn start_with(setup: Setup, swarm: Option<Arc<FakeSwarm>>) -> Self {
        let tracker = Arc::new(FakeTracker::on(setup.clock.clone()));
        Self::start_tracked(setup, swarm, tracker).await
    }

    pub async fn beside_http(setup: Setup) -> Self {
        let http: Arc<dyn ProtocolPort> = Arc::new(GatedProtocol::open());
        let tracker = Arc::new(FakeTracker::on(setup.clock.clone()));
        let protocols = Protocols {
            swarm: None,
            tracker,
            others: vec![http],
        };
        Self::start_over(setup, protocols).await
    }

    pub async fn start_tracked(
        setup: Setup,
        swarm: Option<Arc<FakeSwarm>>,
        tracker: Arc<FakeTracker>,
    ) -> Self {
        let protocols = Protocols {
            swarm,
            tracker,
            others: Vec::new(),
        };
        Self::start_over(setup, protocols).await
    }

    async fn start_over(setup: Setup, protocols: Protocols) -> Self {
        let Protocols {
            swarm,
            tracker,
            others,
        } = protocols;
        let swarm = swarm.unwrap_or_else(|| Arc::new(FakeSwarm::with_clock(setup.clock.clone())));
        let events = Arc::new(RecordingSink::default());
        let mut protocols: Vec<Arc<dyn ProtocolPort>> = vec![swarm.clone()];
        protocols.extend(others);
        let ports = Ports {
            plugins: Arc::new(bw_testkit::fakes::NoPlugins::default()),
            state: setup.state.clone(),
            storage: setup.storage.clone(),
            protocols,
            clock: setup.clock,
            events: events.clone(),
            net_env: setup.net_env,
            verifiers: vec![Arc::new(FnvVerifier::default())],
            credentials: setup.credentials,
            random: Arc::new(bw_testkit::fakes::SeededRandom::default()),
            trackers: tracker.clone(),
            drives: Arc::new(bw_testkit::fakes::FakeDrives::default()),
            instance: bw_testkit::fakes::TEST_INSTANCE,
            data_dir: None,
        };
        let engine = Engine::start(ports, setup.settings, setup.layers)
            .await
            .expect("engine starts");
        Self {
            engine,
            state: setup.state,
            storage: setup.storage,
            swarm,
            tracker,
            events,
            woke: setup.woke,
        }
    }

    pub async fn restart(self, settings: bw_app::Settings) -> Self {
        self.engine.stop().await;
        let setup = Setup {
            state: self.state,
            storage: self.storage,
            settings,
            ..Setup::default()
        };
        Self::start_tracked(setup, Some(self.swarm), self.tracker).await
    }

    pub fn seed(&self, builder: &TorrentBuilder, contents: &[Vec<u8>], script: Script) -> Arc<Vec<u8>> {
        let bytes = builder.build();
        self.swarm.seed(&bytes, contents, script);
        Arc::new(bytes)
    }

    pub async fn hold_queue(&self) {
        let queue = self.engine.default_queue();
        self.engine.pause_queue(queue).await.expect("queue pauses");
    }

    pub async fn add(&self, source: TorrentSource) -> JobRecord {
        self.add_new(NewTorrent::new(source)).await
    }

    pub async fn add_new(&self, new: NewTorrent) -> JobRecord {
        let added = self.engine.add_torrents(vec![new], OnDuplicate::Add).await;
        added.expect("torrent added").jobs.remove(0)
    }

    pub fn watch(&self) -> Watch {
        Watch::new(vec![
            self.state.commits(),
            self.events.published(),
            self.woke.clone(),
            self.tracker.changes(),
        ])
    }

    pub async fn wait_for(&self, id: JobId, condition: impl Fn(&JobRecord) -> bool) -> JobRecord {
        let look = async || {
            let job = self.engine.job(id).await.expect("job exists");
            // A job that ended another way never gets there: say so now.
            let has_ended = matches!(job.status.state, State::Failed(_) | State::Complete);
            assert!(condition(&job) || !has_ended, "the job ended elsewhere: {job:?}");
            if condition(&job) {
                Ok(job)
            } else {
                Err(format!("{job:?}"))
            }
        };
        self.until("the job get there", look).await
    }

    /// Fails after [`MOST_CHANGES`] changes without a match, so a job stuck in a
    /// loop fails at once instead of running out paused time.
    pub async fn until<T>(&self, what: &str, look: impl AsyncFnMut() -> Result<T, String>) -> T {
        self.watch().until_within(what, MOST_CHANGES, look).await
    }
}

pub fn two_files(version: Version) -> (TorrentBuilder, Vec<Vec<u8>>) {
    let first: Vec<u8> = (0..40_000).map(|index| (index % 251) as u8).collect();
    let second: Vec<u8> = (0..30_000).map(|index| (index % 241) as u8).collect();
    let builder = TorrentBuilder::new("album", version)
        .file(&["a.bin"], first.clone())
        .file(&["b.bin"], second.clone());
    (builder, vec![first, second])
}

pub fn placed(path: &str) -> std::path::PathBuf {
    folder().join(path)
}

pub fn slow() -> bw_app::Settings {
    bw_app::Settings {
        retry_base: Duration::from_secs(3600),
        retry_cap: Duration::from_secs(3600),
        ..settings()
    }
}

pub fn is_paused(state: State) -> bool {
    matches!(state, State::Paused { .. })
}

pub async fn part_of(storage: &MemoryStorage, path: &str) -> Option<u64> {
    let target = bw_core::path::TargetPath::new(placed(path)).expect("absolute");
    storage.part_size(&target).await.expect("part_size")
}

pub fn under(settings: Settings) -> Setup {
    Setup {
        settings,
        ..Setup::default()
    }
}

pub fn download(name: &str, directory: Option<PathBuf>) -> NewJob {
    let mut new = NewJob::from(AddJob {
        input: Locator::parse(URL).expect("URL"),
        directory,
        queue: None,
    });
    new.name = Some(name.to_owned());
    new
}

pub async fn add_album(fixture: &SwarmFixture) -> JobRecord {
    let (builder, contents) = two_files(Version::V1);
    let bytes = fixture.seed(&builder, &contents, Script::default());
    fixture.add(TorrentSource::File(bytes)).await
}
