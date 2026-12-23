//! The model's world: an engine on a manual clock over gated fakes, two
//! queues of one or two slots, eight jobs in mixed states, and in some
//! worlds a thousand and one finished jobs, so removals and restores take
//! more than one batch.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use bw_app::{AddJob, BATCH, Engine, Layers, NewQueue, Ports, QueueChange, Settings};
use bw_core::ids::{JobId, QueueId};
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::ports::{JobRecord, StatePort, StateWrite};
use bw_core::time::Timestamp;
use bw_testkit::fakes::{
    FakeNetEnv, FnvVerifier, ManualClock, MemoryCredentials, MemoryState, MemoryStorage, RecordingSink,
};

use super::protocol::ModelProtocol;
use super::rng::Draw;
use crate::support::gated_state::GatedState;
use crate::support::{active_job, folder, idle};

/// The jobs every world starts with.
const JOBS: usize = 8;
/// Retries wait at most this long (full jitter).
pub const RETRY: Duration = Duration::from_secs(30);

pub struct World {
    pub engine: Engine,
    pub state: Arc<MemoryState>,
    pub port: Arc<GatedState>,
    pub storage: Arc<MemoryStorage>,
    pub events: Arc<RecordingSink>,
    pub protocol: Arc<ModelProtocol>,
    pub clock: Arc<ManualClock>,
    pub queues: Vec<QueueId>,
    /// Every job the model made, by its link, in the order made.
    pub jobs: Vec<(JobId, String)>,
    /// The finished jobs a large world starts with.
    pub fillers: Vec<JobId>,
}

pub fn link(n: usize) -> String {
    format!("https://example.com/m/m{n}.bin")
}

/// Where a job named `name` keeps its file.
pub fn path_of(name: &str) -> PathBuf {
    folder().join(name)
}

fn settings() -> Settings {
    Settings {
        retry_base: RETRY,
        retry_cap: RETRY,
        checkpoint_interval: Duration::ZERO,
        read_timeout: Duration::from_secs(24 * 60 * 60),
        stall_after: Duration::from_secs(12 * 60 * 60),
        ..Settings::new(folder())
    }
}

impl World {
    pub async fn build(draw: &mut Draw) -> Self {
        let world = Self::start().await;
        let mut world = world.with_queues(draw).await;
        for n in 0..JOBS {
            world.add_one(n, draw).await;
        }
        idle().await;
        world.pause_some(draw).await;
        if draw.chance(1, 4) {
            world.fill().await;
        }
        idle().await;
        world
    }

    async fn start() -> Self {
        let state = Arc::new(MemoryState::default());
        let port = Arc::new(GatedState::new(Arc::clone(&state)));
        let storage = Arc::new(MemoryStorage::default().with_folder(folder()));
        let events = Arc::new(RecordingSink::default());
        let protocol = Arc::new(ModelProtocol::default());
        let clock = Arc::new(ManualClock::new(Timestamp(1_700_000_000)));
        let ports = Ports {
            state: port.clone(),
            storage: storage.clone(),
            protocols: vec![protocol.clone()],
            clock: clock.clone(),
            events: events.clone(),
            net_env: Arc::new(FakeNetEnv::default()),
            verifiers: vec![Arc::new(FnvVerifier::default())],
            credentials: Arc::new(MemoryCredentials::default()),
        };
        let engine = Engine::start(ports, settings(), Layers::default())
            .await
            .expect("engine starts");
        let queues = vec![engine.default_queue()];
        Self {
            engine,
            state,
            port,
            storage,
            events,
            protocol,
            clock,
            queues,
            jobs: Vec::new(),
            fillers: Vec::new(),
        }
    }

    async fn with_queues(mut self, draw: &mut Draw) -> Self {
        let slots = |draw: &mut Draw| u16::from(draw.chance(1, 2)) + 1;
        let change = QueueChange {
            max_active: Some(slots(draw)),
            ..QueueChange::default()
        };
        let default = self.queues[0];
        self.engine.update_queue(default, change).await.expect("slots");
        let second = NewQueue {
            name: "Second".to_owned(),
            max_active: slots(draw),
            directory: None,
            download_limit: None,
        };
        let queue = self.engine.create_queue(second).await.expect("queue");
        self.queues.push(queue.id);
        self
    }

    /// Adds job `n`, which finishes at once, fails its first open, or holds.
    async fn add_one(&mut self, n: usize, draw: &mut Draw) {
        let url = link(n);
        match draw.below(3) {
            0 => self.protocol.finish(&url),
            1 => self.protocol.fail_next_open(&url),
            _ => {}
        }
        let add = AddJob {
            input: Locator::parse(&url).expect("link"),
            directory: None,
            queue: Some(self.queues[draw.below(2)]),
        };
        let job = self.engine.add(add).await.expect("add");
        self.jobs.push((job.id, url));
        idle().await;
    }

    async fn pause_some(&mut self, draw: &mut Draw) {
        let ids: Vec<JobId> = self
            .jobs
            .iter()
            .filter(|_| draw.chance(1, 4))
            .map(|(id, _)| *id)
            .collect();
        self.engine.pause_jobs(&ids).await.expect("pause");
    }

    /// Puts [`BATCH`] + 1 finished jobs and their files in place.
    async fn fill(&mut self) {
        let queue = self.queues[0];
        let records: Vec<JobRecord> = (1..=BATCH as u64 + 1)
            .map(|n| JobRecord {
                id: JobId::from_parts(n, u128::from(n) + 7),
                name: format!("fill-{n}.bin"),
                position: 1_000 + i64::try_from(n).expect("small"),
                state: State::Complete,
                ..active_job(queue)
            })
            .collect();
        for record in &records {
            self.storage.put_file(path_of(&record.name), b"done");
        }
        self.fillers = records.iter().map(|job| job.id).collect();
        let writes = records.into_iter().map(StateWrite::put_job).collect();
        self.state.commit(writes).await.expect("fill");
    }

    /// The link job `id` was added from.
    pub fn link_of(&self, id: JobId) -> String {
        let made = self.jobs.iter().find(|(job, _)| *job == id);
        made.map(|(_, link)| link.clone()).expect("a job the model made")
    }

    /// The jobs on the list, as the store has them.
    pub async fn listed(&self) -> Vec<JobRecord> {
        self.state.jobs(None).await.expect("jobs")
    }
}
