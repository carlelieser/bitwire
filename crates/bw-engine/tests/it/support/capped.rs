//! A download from a server that caps each connection at 1 MB/s, on a
//! manual clock the test moves one step at a time (FEATURES F-2.1). Before
//! each step every sleep the last one woke has run, every response the
//! server is sending waits on its rate cap, and, while the speed is
//! measured, every request the engine made has reached the server and every
//! byte the server sent has reached the engine: the clock never runs ahead
//! of the data, so the speed is arithmetic on the clock.

use std::sync::Arc;
use std::time::Duration;

use bw_adapter_http::HttpProtocol;
use bw_app::{AddJob, Engine, Layers, Ports, Settings};
use bw_core::ids::JobId;
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::ports::DomainEvent;
use bw_core::time::Timestamp;
use bw_testkit::fakes::{
    FakeNetEnv, ManualClock, MemoryCredentials, MemoryState, MemoryStorage, RecordingSink, Sleeper,
};
use bw_testkit::server::{FaultServer, Resource};
use tokio::sync::watch;

use super::tap::Tap;

pub const PATH: &str = "/data.bin";
/// Bytes per second each connection may take.
pub const RATE: u64 = 1_000_000;
/// The probe's range, which every download asks for first.
const PROBED: &str = "bytes=0-0";
/// The server sends a connection's body a frame at a time, one every
/// 1.024 ms at the cap.
const FRAME_PERIOD: Duration = Duration::from_micros(1_024);
/// Where the speed is measured, from the first range request on: inside
/// the three seconds each connection's share lasts at the cap, and whole
/// frame periods long, so every connection sends the same whole number of
/// frames in it however its frames line up with the window's ends.
const WINDOW_START: Duration = FRAME_PERIOD.saturating_mul(500);
const WINDOW: Duration = FRAME_PERIOD.saturating_mul(2_000);
/// A download that has not ended by then on the clock never will.
const LIMIT: Duration = Duration::from_secs(600);

pub struct Capped {
    pub server: FaultServer,
    pub data: Vec<u8>,
    pub storage: Arc<MemoryStorage>,
    clock: Arc<ManualClock>,
    tap: Arc<Tap>,
    events: Arc<RecordingSink>,
    engine: Engine,
}

pub fn folder() -> std::path::PathBuf {
    std::env::temp_dir().join("bitwire-speed")
}

impl Capped {
    /// An engine allowed `connections` per job, and a file that gives
    /// each of them three seconds at the cap.
    pub async fn start(connections: usize) -> Self {
        let clock = Arc::new(ManualClock::new(Timestamp(1_700_000_000)));
        let server = FaultServer::start_on(clock.clone()).await;
        let size = connections as u64 * 3 * RATE;
        let data: Vec<u8> = (0..size).map(|offset| (offset % 251) as u8).collect();
        server.serve(PATH, Resource::new(data.clone()));
        server.limit_rate(Some(RATE));
        let http = HttpProtocol::new(clock.clone()).expect("client builds");
        let tap = Arc::new(Tap::new(Arc::new(http)));
        let storage = Arc::new(MemoryStorage::default().with_folder(folder()));
        let events = Arc::new(RecordingSink::default());
        let ports = Ports {
            plugins: Arc::new(bw_testkit::fakes::NoPlugins::default()),
            state: Arc::new(MemoryState::default()),
            storage: storage.clone(),
            protocols: vec![tap.clone()],
            clock: clock.clone(),
            events: events.clone(),
            net_env: Arc::new(FakeNetEnv::default()),
            verifiers: Vec::new(),
            credentials: Arc::new(MemoryCredentials::default()),
            random: Arc::new(bw_testkit::fakes::SeededRandom::default()),
            trackers: Arc::new(bw_testkit::fakes::FakeTracker::default()),
            drives: Arc::new(bw_testkit::fakes::FakeDrives::default()),
            instance: bw_testkit::fakes::TEST_INSTANCE,
        };
        let engine = engine(ports, connections).await;
        Self {
            server,
            data,
            storage,
            clock,
            tap,
            events,
            engine,
        }
    }

    pub async fn add(&self) -> JobId {
        let add = AddJob {
            input: Locator::Url(self.server.url(PATH)),
            directory: None,
            queue: None,
        };
        self.engine.add(add).await.expect("add").id
    }

    /// The bytes per second the engine received over the measured window,
    /// once the download has ended.
    pub async fn measure(&self, job: JobId) -> u64 {
        let started = self.step_until(LIMIT, |capped| capped.has_asked_a_range()).await;
        self.step_until(started + WINDOW_START, |_| false).await;
        let first = self.tap.delivered();
        self.step_until(started + WINDOW_START + WINDOW, |_| false).await;
        let last = self.tap.delivered();
        self.finish(job).await;
        let per_second = u128::from(last - first) * 1_000_000_000 / WINDOW.as_nanos();
        u64::try_from(per_second).expect("a speed fits")
    }

    /// Moves the clock to each sleep due in turn, settled before each step,
    /// until `is_done` holds or the clock reaches `to`; returns the time.
    async fn step_until(&self, to: Duration, is_done: impl Fn(&Self) -> bool) -> Duration {
        let mut watched = self.watch();
        loop {
            self.settle(&mut watched, true).await;
            let now = self.clock.elapsed();
            if is_done(self) || now >= to {
                return now;
            }
            match self.next_due() {
                Some(due) => self.clock.advance_to(due.min(to)),
                None => watched.changed().await,
            }
        }
    }

    /// Whether the engine asked for a range past the probe's.
    fn has_asked_a_range(&self) -> bool {
        let requests = self.server.requests();
        requests
            .iter()
            .any(|request| request.range.as_deref() != Some(PROBED))
    }

    /// Steps until the job completes; fails when it fails or outlasts [`LIMIT`].
    async fn finish(&self, job: JobId) {
        let mut watched = self.watch();
        loop {
            self.settle(&mut watched, false).await;
            if self.is_complete(job) {
                return;
            }
            assert!(self.clock.elapsed() < LIMIT, "the download outlasted {LIMIT:?}");
            match self.next_due() {
                Some(due) => self.clock.advance_to(due),
                None => watched.changed().await,
            }
        }
    }

    fn watch(&self) -> Watched {
        Watched {
            sleepers: self.clock.watch_sleepers(),
            server: self.server.changes(),
            tap: self.tap.changes(),
            events: self.events.published(),
        }
    }

    async fn settle(&self, watched: &mut Watched, is_exact: bool) {
        while !self.is_settled(is_exact) {
            watched.changed().await;
        }
    }

    /// No sleep the clock woke is still to run, every response the server
    /// is sending waits on its rate cap, and, when `is_exact`, the server
    /// has every request the engine made and the engine every body byte
    /// the server sent. Past the measured window the last is not asked: a
    /// connection racing another for the last bytes may close before its
    /// request goes out or before it read all the server sent it.
    fn is_settled(&self, is_exact: bool) -> bool {
        let now = self.clock.elapsed();
        if self.clock.sleepers().iter().any(|sleeper| sleeper.due <= now) {
            return false;
        }
        let connections = self.server.connections();
        if connections.pacing != connections.in_flight {
            return false;
        }
        !is_exact || self.has_met(connections.body_bytes)
    }

    /// Whether the server has every request the engine made, and the
    /// engine the `sent` body bytes.
    fn has_met(&self, sent: u64) -> bool {
        let is_asked = self.tap.requests() == self.server.requests().len() as u64;
        is_asked && self.tap.delivered() == sent
    }

    fn next_due(&self) -> Option<Duration> {
        self.clock.sleepers().iter().map(|sleeper| sleeper.due).min()
    }

    fn is_complete(&self, job: JobId) -> bool {
        let mut is_complete = false;
        for event in self.events.events() {
            if let DomainEvent::JobState { job: id, current, .. } = event
                && id == job
            {
                assert!(!matches!(current, State::Failed(_)), "the download failed");
                is_complete = current == State::Complete;
            }
        }
        is_complete
    }
}

/// Everything a step waits on.
struct Watched {
    sleepers: watch::Receiver<Vec<Sleeper>>,
    server: watch::Receiver<u64>,
    tap: watch::Receiver<u64>,
    events: watch::Receiver<u64>,
}

impl Watched {
    /// Completes once any of them changes.
    async fn changed(&mut self) {
        tokio::select! {
            _ = self.sleepers.changed() => {}
            _ = self.server.changed() => {}
            _ = self.tap.changed() => {}
            _ = self.events.changed() => {}
        }
    }
}

async fn engine(ports: Ports, connections: usize) -> Engine {
    let settings = Settings {
        connections_per_job: connections,
        min_segment: 512 * 1024,
        checkpoint_interval: Duration::from_secs(1),
        ..Settings::new(folder())
    };
    Engine::start(ports, settings, Layers::default())
        .await
        .expect("engine starts")
}
