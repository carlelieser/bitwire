//! A real-time clock and an engine wired to fakes and the gated protocol.
#![allow(
    dead_code,
    unused_imports,
    reason = "each test binary uses part of the shared support"
)]

mod breaking;
mod gated;
pub mod held;
mod paused;
pub mod quiet_host;
mod streams;

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use async_trait::async_trait;
use bw_app::{AppError, Engine, Layers, Ports, Settings};
use bw_core::ids::JobId;
use bw_core::job::State;
use bw_core::ports::{ClockPort, JobRecord};
use bw_core::time::Timestamp;
use bw_testkit::fakes::{FakeNetEnv, MemoryState, MemoryStorage, RecordingSink};
use bytes::Bytes;

pub use breaking::{Break, Breaking, Request};
pub use gated::GatedProtocol;
pub use paused::PausedClock;

pub const URL: &str = "https://example.com/files/file.bin";
/// One segment-map block.
pub const BLOCK: u64 = 64 * 1024;

/// Four blocks of bytes that differ from block to block.
pub fn body() -> Bytes {
    (0..4 * BLOCK)
        .map(|index| (index % 251) as u8)
        .collect::<Vec<u8>>()
        .into()
}

/// Real monotonic time and sleeps, with a wall time that moves only when
/// set, so a test can say how many seconds pass between two steps.
pub struct SetWallClock(AtomicI64);

impl SetWallClock {
    pub fn at(seconds: i64) -> Self {
        Self(AtomicI64::new(seconds))
    }

    pub fn set(&self, seconds: i64) {
        self.0.store(seconds, Ordering::SeqCst);
    }
}

#[async_trait]
impl ClockPort for SetWallClock {
    fn now(&self) -> Instant {
        Instant::now()
    }

    fn wall(&self) -> Timestamp {
        Timestamp(self.0.load(Ordering::SeqCst))
    }

    async fn sleep(&self, duration: Duration) {
        tokio::time::sleep(duration).await;
    }
}

/// Wall and monotonic time from the system, with Tokio sleeps.
pub struct RealClock;

#[async_trait]
impl ClockPort for RealClock {
    fn now(&self) -> Instant {
        Instant::now()
    }

    fn wall(&self) -> Timestamp {
        let seconds = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("after 1970")
            .as_secs();
        Timestamp(i64::try_from(seconds).expect("fits"))
    }

    async fn sleep(&self, duration: Duration) {
        tokio::time::sleep(duration).await;
    }
}

pub struct Fixture {
    pub engine: Engine,
    pub storage: Arc<MemoryStorage>,
    pub events: Arc<RecordingSink>,
    pub protocol: Arc<GatedProtocol>,
    pub net_env: Arc<FakeNetEnv>,
}

pub fn folder() -> PathBuf {
    std::env::temp_dir().join("bitwire-app-tests")
}

pub fn settings() -> Settings {
    Settings {
        retry_base: Duration::from_millis(1),
        checkpoint_interval: Duration::ZERO,
        ..Settings::new(folder())
    }
}

/// What an engine starts on, besides its protocol.
pub struct Setup {
    pub state: Arc<MemoryState>,
    pub storage: Arc<MemoryStorage>,
    pub settings: Settings,
    pub layers: Layers,
    pub clock: Arc<dyn ClockPort>,
    pub net_env: Arc<FakeNetEnv>,
}

impl Default for Setup {
    fn default() -> Self {
        Self {
            state: Arc::default(),
            storage: Arc::new(
                MemoryStorage::default()
                    .with_folder(folder())
                    .with_folder(folder().join("elsewhere")),
            ),
            settings: settings(),
            layers: Layers::default(),
            clock: Arc::new(RealClock),
            net_env: Arc::default(),
        }
    }
}

impl Fixture {
    pub async fn start(protocol: GatedProtocol) -> Self {
        Self::start_on(Arc::new(MemoryState::default()), protocol).await
    }

    pub async fn start_on(state: Arc<MemoryState>, protocol: GatedProtocol) -> Self {
        Self::start_with(
            Setup {
                state,
                ..Setup::default()
            },
            protocol,
        )
        .await
    }

    pub async fn start_with(setup: Setup, protocol: GatedProtocol) -> Self {
        Self::try_start_with(setup, protocol)
            .await
            .expect("engine starts")
    }

    pub async fn try_start_with(setup: Setup, protocol: GatedProtocol) -> Result<Self, AppError> {
        let Setup {
            state,
            storage,
            settings,
            layers,
            clock,
            net_env,
        } = setup;
        let events = Arc::new(RecordingSink::default());
        let protocol = Arc::new(protocol);
        let ports = Ports {
            state,
            storage: storage.clone(),
            protocols: vec![protocol.clone()],
            clock,
            events: events.clone(),
            net_env: net_env.clone(),
        };
        let engine = Engine::start(ports, settings, layers).await?;
        Ok(Self {
            engine,
            storage,
            events,
            protocol,
            net_env,
        })
    }

    /// An engine whose streams fail at `rule`'s break, over `protocol`.
    pub async fn start_breaking(setup: Setup, protocol: GatedProtocol, rule: Break) -> (Self, Arc<Breaking>) {
        let protocol = Arc::new(protocol);
        let breaking = Arc::new(Breaking::new(Arc::clone(&protocol), rule));
        let events = Arc::new(RecordingSink::default());
        let ports = Ports {
            state: setup.state,
            storage: setup.storage.clone(),
            protocols: vec![breaking.clone()],
            clock: setup.clock,
            events: events.clone(),
            net_env: setup.net_env.clone(),
        };
        let engine = Engine::start(ports, setup.settings, setup.layers)
            .await
            .expect("engine starts");
        let fixture = Self {
            engine,
            storage: setup.storage,
            events,
            protocol,
            net_env: setup.net_env,
        };
        (fixture, breaking)
    }

    /// Polls until the job satisfies `condition`, for at most five seconds.
    pub async fn wait_for(&self, id: JobId, condition: impl Fn(&JobRecord) -> bool) -> JobRecord {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let job = self.engine.job(id).await.expect("job exists");
            if condition(&job) {
                return job;
            }
            assert!(
                Instant::now() < deadline,
                "job never got there; last seen {job:?}"
            );
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    }

    pub async fn wait_for_state(&self, id: JobId, state: State) -> JobRecord {
        self.wait_for(id, |job| job.state == state).await
    }
}

/// Polls until `condition` holds, for at most five seconds.
pub async fn until(what: &str, condition: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !condition() {
        assert!(Instant::now() < deadline, "never saw {what}");
        tokio::time::sleep(Duration::from_millis(2)).await;
    }
}
