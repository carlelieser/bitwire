//! An engine on [`Served`], whose events a test can wait on and whose
//! reads it can hold, so assertions follow events.

use std::sync::Arc;

use bw_app::{AddJob, Engine, Layers, NewJob, Ports, Settings, Tuning};
use bw_core::checksum::Checksum;
use bw_core::ids::JobId;
use bw_core::locator::Locator;
use bw_core::log::LogEvent;
use bw_core::ports::{DomainEvent, EventSink, JobRecord, VerifyPort};
use bw_testkit::fakes::{FakeNetEnv, MemoryState, MemoryStorage, PausedClock};
use tokio::sync::watch;

use super::counting::Counting;
use super::held_reads::HeldReads;
use super::served::{HASH_CHUNK, Served, UNIT};
use super::{URL, folder, within};

/// Keeps every event and wakes waiters on each.
#[derive(Default)]
pub struct Events {
    pub seen: std::sync::Mutex<Vec<DomainEvent>>,
    pub count: watch::Sender<usize>,
}

impl EventSink for Events {
    fn publish(&self, event: DomainEvent) {
        self.seen.lock().expect("events").push(event);
        self.count.send_modify(|count| *count += 1);
    }
}

impl Events {
    /// The `verifiedBytes` of every progress event that had one, in order.
    pub fn verified_bytes(&self) -> Vec<u64> {
        let seen = self.seen.lock().expect("events");
        let verified = seen.iter().filter_map(|event| match event {
            DomainEvent::JobProgress { verified_bytes, .. } => *verified_bytes,
            _ => None,
        });
        verified.collect()
    }
}

pub struct Setup {
    pub state: Arc<MemoryState>,
    pub storage: Arc<MemoryStorage>,
    pub protocol: Arc<Served>,
    pub connections: usize,
    /// Reads of the part from here on wait for [`HeldReads::release`].
    pub hold_reads_from: u64,
    /// The most a request asks for once responses give content digests.
    pub piece: u64,
    /// `retry.max_attempts`.
    pub max_attempts: u32,
    /// The download limit in bytes per second, when there is one.
    pub download_limit: Option<u64>,
}

impl Setup {
    /// A fresh engine's ports, with one connection per job.
    pub fn new(protocol: Arc<Served>) -> Self {
        Self {
            state: Arc::default(),
            storage: storage(),
            protocol,
            connections: 1,
            hold_reads_from: u64::MAX,
            piece: Tuning::default().checked_piece,
            max_attempts: super::settings().max_attempts,
            download_limit: None,
        }
    }
}

fn settings(connections: usize, piece: u64, max_attempts: u32) -> Settings {
    let defaults = super::settings();
    Settings {
        connections_per_job: connections,
        min_segment: UNIT,
        max_attempts,
        tuning: Tuning {
            hash_chunk: HASH_CHUNK,
            checked_piece: piece,
            ..defaults.tuning
        },
        ..defaults
    }
}

pub struct Fixture {
    pub engine: Engine,
    pub events: Arc<Events>,
    pub storage: Arc<MemoryStorage>,
    pub reads: Arc<HeldReads>,
}

/// An engine on `ports`, at `download_limit` when it has one.
async fn started(ports: Ports, settings: Settings, download_limit: Option<u64>) -> Engine {
    let engine = Engine::start(ports, settings, Layers::default())
        .await
        .expect("engine starts");
    if download_limit.is_some() {
        engine.set_download_limit(download_limit).await.expect("limit");
    }
    engine
}

impl Fixture {
    pub async fn start(setup: Setup) -> Self {
        Self::start_verifying(setup, Arc::new(Counting::default())).await
    }

    pub async fn start_verifying(setup: Setup, verifier: Arc<dyn VerifyPort>) -> Self {
        let Setup {
            state,
            storage,
            protocol,
            connections,
            hold_reads_from,
            piece,
            max_attempts,
            download_limit,
        } = setup;
        let events = Arc::new(Events::default());
        let reads = Arc::new(HeldReads::new(storage.clone()));
        reads.hold_from(hold_reads_from);
        let ports = Ports {
            plugins: std::sync::Arc::new(bw_testkit::fakes::NoPlugins::default()),
            state,
            storage: reads.clone(),
            protocols: vec![protocol],
            clock: Arc::new(PausedClock::default()),
            events: events.clone(),
            net_env: Arc::new(FakeNetEnv::default()),
            verifiers: vec![verifier],
            credentials: Arc::new(bw_testkit::fakes::MemoryCredentials::default()),
            random: Arc::new(bw_testkit::fakes::SeededRandom::default()),
            trackers: Arc::new(bw_testkit::fakes::FakeTracker::default()),
            drives: Arc::new(bw_testkit::fakes::FakeDrives::default()),
            instance: bw_testkit::fakes::TEST_INSTANCE,
        };
        let settings = settings(connections, piece, max_attempts);
        let engine = started(ports, settings, download_limit).await;
        Self {
            engine,
            events,
            storage,
            reads,
        }
    }

    pub async fn add(&self) -> JobId {
        self.add_checked(None).await
    }

    /// Adds the download with the user's `checksum`.
    pub async fn add_checked(&self, checksum: Option<Checksum>) -> JobId {
        let job = AddJob {
            input: Locator::parse(URL).expect("fixture URL"),
            directory: None,
            queue: None,
        };
        let new = NewJob {
            checksums: checksum.into_iter().collect(),
            ..job.into()
        };
        self.engine.add(new).await.expect("add").id
    }

    /// The job once `condition` holds, checked again after every event;
    /// panics when nothing but time is left to happen first.
    /// What the job's log holds, oldest first.
    pub async fn logged(&self, id: JobId) -> Vec<LogEvent> {
        let (_, log) = self.engine.job_and_log(id, None).await.expect("log");
        log.entries.into_iter().map(|logged| logged.entry.event).collect()
    }

    pub async fn until(&self, id: JobId, condition: impl Fn(&JobRecord) -> bool) -> JobRecord {
        let mut count = self.events.count.subscribe();
        let search = async {
            loop {
                let job = self.engine.job(id).await.expect("job exists");
                if condition(&job) {
                    return job;
                }
                count.changed().await.expect("the engine publishes");
            }
        };
        let last = within(search).await;
        last.unwrap_or_else(|| panic!("job {id} never reached the state the test waits for"))
    }

    pub async fn settled(&self, id: JobId) -> JobRecord {
        self.until(id, |job| job.state.is_terminal()).await
    }

    /// Returns once a read waits at the hold.
    pub async fn held(&self) {
        let mut waiting = self.reads.waiting.subscribe();
        let reached = within(waiting.wait_for(|count| *count > 0)).await;
        assert!(reached.is_some(), "no read reached the hold");
    }

    pub fn target(&self) -> std::path::PathBuf {
        folder().join("file.bin")
    }
}

/// What a first engine left when it stopped with `served.gate_at` bytes of
/// the job on disk: the job, and the state and storage a next engine
/// resumes from.
pub async fn stopped_at(served: Served) -> (JobId, Arc<MemoryState>, Arc<MemoryStorage>) {
    let (state, storage) = (Arc::new(MemoryState::default()), self::storage());
    let held = Arc::new(served);
    let first = Fixture::start(Setup {
        state: state.clone(),
        storage: storage.clone(),
        ..Setup::new(held.clone())
    })
    .await;
    let id = first.add().await;
    let mut reached = held.reached.subscribe();
    let is_reached = within(reached.wait_for(|is_held| *is_held)).await.is_some();
    assert!(is_reached, "the download never reached the gate");
    first.engine.stop().await;
    (id, state, storage)
}

pub fn storage() -> Arc<MemoryStorage> {
    Arc::new(MemoryStorage::default().with_folder(folder()))
}
