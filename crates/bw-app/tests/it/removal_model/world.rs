//! The model's world: an engine process on a manual clock over a store and
//! a disk that outlive it, two queues of one or two slots, jobs of several
//! kinds, links that clash on one name, and jobs left failed or waiting for
//! input. A process can crash, or end once its stop returns, and a new one
//! starts over what it left.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use bw_app::{AddJob, Engine, Layers, NewQueue, Ports, QueueChange, Settings};
use bw_core::api::settings::CategorySetting;
use bw_core::category::Categories;
use bw_core::ids::{JobId, QueueId};
use bw_core::job::{Failure, JobErrorKind, PauseReason, State};
use bw_core::locator::Locator;
use bw_core::path::NameFolding;
use bw_core::ports::{JobRecord, StatePort, StateWrite};
use bw_core::time::Timestamp;
use bw_testkit::fakes::{
    FakeNetEnv, FnvVerifier, ManualClock, MemoryCredentials, MemoryState, MemoryStorage,
};

use super::disk::SharedDisk;
use super::fence::{Fence, Gates};
use super::ledger::{Entry, Ledger, Sink};
use super::protocol::ModelProtocol;
use super::rng::Draw;
use super::store;
use crate::support::{active_job, folder, idle};

/// Retries wait at most this long (full jitter).
pub const RETRY: Duration = Duration::from_secs(30);
/// The id of the category the model adds and drops, for `.mp4` files.
pub const CLIPS: &str = "clips";

/// Seconds of wall time set aside for each sequence, far more than one runs.
const SEQUENCE_SPAN: i64 = 1_000_000;
/// How many jobs a bulk call decides at once, so a few span batches.
pub const BATCH: usize = 3;
/// The links of the jobs a past run left failed and waiting for input.
const STILL: [&str; 2] = [
    "https://example.com/s/failed.bin",
    "https://example.com/s/input.bin",
];
/// The links jobs are made from; the last two clash on a name with others.
const LINKS: [&str; 10] = [
    "https://example.com/m/m0.bin",
    "https://example.com/m/m1.zip",
    "https://example.com/m/m2.mp4",
    "https://example.com/m/m3.bin",
    "https://example.com/m/m4.zip",
    "https://example.com/m/m5.mp4",
    "https://example.com/m/m6.bin",
    "https://example.com/m/m7.bin",
    "https://example.com/n/m0.bin",
    "https://example.com/n/M1.zip",
];

pub struct World {
    pub clock: Arc<ManualClock>,
    pub ledger: Arc<Ledger>,
    pub gates: Arc<Gates>,
    pub store: store::Shared,
    pub disk: SharedDisk,
    pub protocol: Arc<ModelProtocol>,
    pub is_case_insensitive: bool,
    pub queues: Vec<QueueId>,
    /// Each queue's slots, in the order of `queues`.
    pub slots: Vec<u16>,
    /// Every job the model made, with its link, in the order made.
    pub jobs: Mutex<Vec<(JobId, String)>>,
    process: Mutex<Option<(Engine, Arc<Fence>)>>,
}

pub fn settings() -> Settings {
    Settings {
        retry_base: RETRY,
        retry_cap: RETRY,
        checkpoint_interval: Duration::ZERO,
        read_timeout: Duration::from_secs(24 * 60 * 60),
        stall_after: Duration::from_secs(12 * 60 * 60),
        batch_size: BATCH,
        undo_window: super::undos::WINDOW,
        categories: Categories {
            user: vec![clips().into()],
            ..Categories::default()
        },
        ..Settings::new(folder())
    }
}

/// The user category the model starts with, and drops and adds back.
pub fn clips() -> CategorySetting {
    CategorySetting {
        id: CLIPS.to_owned(),
        name: "Clips".to_owned(),
        extensions: vec!["mp4".to_owned()],
        folder: None,
    }
}

pub fn link(index: usize) -> &'static str {
    LINKS[index % LINKS.len()]
}

impl World {
    /// The world of sequence `seed`. Its clock starts far past where any
    /// sequence before it in the process ended: the engine's ids are
    /// monotonic within a process, so a sequence replays alone as it ran.
    pub async fn build(draw: &mut Draw, seed: u64) -> Self {
        let seed = i64::try_from(seed).expect("a small seed");
        let start = Timestamp(1_700_000_000 + seed * SEQUENCE_SPAN);
        let world = Self::new(start, draw.chance(1, 3));
        world.start().await;
        let world = world.with_queues(draw).await;
        for index in 0..LINKS.len() {
            world.add_one(index, draw).await;
        }
        world.seed_still().await;
        idle().await;
        world
    }

    /// Puts a failed job and one waiting for input on the list, as a past
    /// run left them.
    async fn seed_still(&self) {
        let failed = State::Failed(Failure {
            kind: JobErrorKind::Network,
            failed_step: None,
        });
        let waiting = State::Paused {
            reason: PauseReason::InputRequired,
            resume_step: None,
        };
        let records = [(STILL[0], failed), (STILL[1], waiting)].map(|(url, state)| JobRecord {
            id: fresh_id(url),
            name: url.rsplit('/').next().expect("a name").to_owned(),
            input: Locator::parse(url).expect("link"),
            position: 100 + i64::from(state.is_terminal()),
            state,
            ..active_job(self.queues[0])
        });
        let writes: Vec<StateWrite> = records.iter().cloned().map(StateWrite::put_job).collect();
        self.store.inner.commit(writes.clone()).await.expect("seed");
        self.ledger.note(Entry::Tx {
            writes,
            is_refused: false,
        });
        let mut jobs = self.jobs.lock().expect("jobs");
        jobs.extend(records.iter().map(|job| (job.id, job.input.to_string())));
    }

    fn new(start: Timestamp, is_case_insensitive: bool) -> Self {
        let clock = Arc::new(ManualClock::new(start));
        let ledger = Arc::new(Ledger::new(Arc::clone(&clock)));
        let gates = Arc::new(Gates::default());
        let folding = NameFolding {
            is_case_insensitive,
            is_normalization_insensitive: false,
        };
        let storage = MemoryStorage::default()
            .with_folder(folder())
            .with_name_folding(folding);
        let store = store::Shared {
            inner: Arc::new(MemoryState::default()),
            ledger: Arc::clone(&ledger),
            gates: Arc::clone(&gates),
            refusal: Arc::default(),
        };
        Self {
            disk: SharedDisk::new(Arc::new(storage), Arc::clone(&ledger), Arc::clone(&gates)),
            clock,
            ledger,
            gates,
            store,
            protocol: Arc::new(ModelProtocol::default()),
            is_case_insensitive,
            queues: Vec::new(),
            slots: Vec::new(),
            jobs: Mutex::default(),
            process: Mutex::default(),
        }
    }

    /// Starts an engine process over what the last one left.
    pub async fn start(&self) {
        let fence = Arc::new(Fence::new(Arc::clone(&self.ledger)));
        let ports = Ports {
            plugins: Arc::new(bw_testkit::fakes::NoPlugins::default()),
            state: self.store.store(&fence),
            storage: self.disk.disk(&fence),
            protocols: vec![self.protocol.clone()],
            clock: self.clock.clone(),
            events: Arc::new(Sink {
                ledger: Arc::clone(&self.ledger),
                fence: Arc::clone(&fence),
            }),
            net_env: Arc::new(FakeNetEnv::default()),
            verifiers: vec![Arc::new(FnvVerifier::default())],
            credentials: Arc::new(MemoryCredentials::default()),
            random: Arc::new(bw_testkit::fakes::SeededRandom::default()),
            trackers: Arc::new(bw_testkit::fakes::FakeTracker::default()),
            drives: Arc::new(bw_testkit::fakes::FakeDrives::default()),
            instance: bw_testkit::fakes::TEST_INSTANCE,
        };
        self.ledger.note(Entry::Started);
        let engine = Engine::start(ports, settings(), Layers::default()).await;
        let engine = engine.expect("the engine starts");
        self.ledger.note(Entry::Up);
        self.process.lock().expect("process").replace((engine, fence));
    }

    /// Ends the engine's process: nothing it still runs reaches the store
    /// or the disk.
    pub fn end(&self) {
        if let Some((_, fence)) = self.process.lock().expect("process").take() {
            fence.end();
            self.storage().close_all();
            self.ledger.note(Entry::Ended);
        }
    }

    /// The engine's process, while one runs.
    pub fn engine(&self) -> Option<Engine> {
        let process = self.process.lock().expect("process");
        process.as_ref().map(|(engine, _)| engine.clone())
    }

    /// The fence of the engine's process, for a stop to end it by.
    pub fn fence(&self) -> Option<Arc<Fence>> {
        let process = self.process.lock().expect("process");
        process.as_ref().map(|(_, fence)| Arc::clone(fence))
    }

    async fn with_queues(mut self, draw: &mut Draw) -> Self {
        let engine = self.engine().expect("a process");
        let slots = |draw: &mut Draw| u16::from(draw.chance(1, 2)) + 1;
        let default = engine.default_queue();
        self.slots = vec![slots(draw), slots(draw)];
        let change = QueueChange {
            max_active: Some(self.slots[0]),
            ..QueueChange::default()
        };
        engine.update_queue(default, change).await.expect("slots");
        let second = NewQueue {
            name: "Second".to_owned(),
            max_active: self.slots[1],
            directory: None,
            download_limit: None,
        };
        let queue = engine.create_queue(second).await.expect("queue");
        self.queues = vec![default, queue.id];
        self
    }

    /// Adds the job of link `index`, which finishes at once, fails its
    /// first open, or holds.
    async fn add_one(&self, index: usize, draw: &mut Draw) {
        let url = link(index);
        match draw.below(3) {
            0 => self.protocol.finish(url),
            1 => self.protocol.fail_next_open(url),
            _ => {}
        }
        let add = AddJob {
            input: Locator::parse(url).expect("link"),
            directory: None,
            queue: Some(self.queues[draw.below(2)]),
        };
        let engine = self.engine().expect("a process");
        let job = engine.add(add).await.expect("add");
        self.jobs.lock().expect("jobs").push((job.id, url.to_owned()));
        idle().await;
    }

    pub fn made(&self) -> Vec<(JobId, String)> {
        self.jobs.lock().expect("jobs").clone()
    }

    pub fn link_of(&self, id: JobId) -> Option<String> {
        let made = self.made();
        made.into_iter().find(|(job, _)| *job == id).map(|(_, link)| link)
    }

    pub fn storage(&self) -> &MemoryStorage {
        &self.disk.inner
    }
}

fn fresh_id(url: &str) -> JobId {
    let seed = url.bytes().fold(7_u64, |sum, byte| {
        sum.wrapping_mul(31).wrapping_add(u64::from(byte))
    });
    JobId::from_parts(seed, u128::from(seed) + 1)
}
