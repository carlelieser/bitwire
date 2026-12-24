//! An engine on paused time, wired to fakes and the gated protocol.

mod breaking;
mod counting;
pub mod faulty_state;
pub mod flowing;
mod gated;
pub mod gated_state;
pub mod held;
pub mod held_host;
pub mod held_reads;
pub mod history;
pub mod hosted;
pub mod idle;
pub mod limited;
pub mod names;
pub mod quiet_host;
mod records;
pub mod served;
mod served_ends;
mod served_faults;
mod served_stream;
pub mod splitting;
mod streams;
pub mod undo;
pub mod verifying;
pub mod view_jobs;
pub mod view_model;
pub mod view_oracle;
mod view_replica;
mod view_steps;
mod wait;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use bw_app::{AppError, Engine, Layers, Ports, Settings};
use bw_core::ids::JobId;
use bw_core::job::State;
use bw_core::log::LogEvent;
use bw_core::ports::{ClockPort, JobRecord, StatePort};
use bw_testkit::fakes::{
    FakeNetEnv, FnvVerifier, MemoryCredentials, MemoryState, MemoryStorage, RecordingSink,
};
use bytes::Bytes;
use tokio::sync::watch;

pub use breaking::{Break, Breaking, Request};
pub use bw_testkit::fakes::PausedClock;
pub use gated::GatedProtocol;
pub use records::active_job;
pub use wait::{Watch, bounded, idle, settled, still, within};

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

pub struct Fixture {
    pub engine: Engine,
    pub state: Arc<MemoryState>,
    /// Sees the wakes of the engine's clock.
    pub woke: watch::Receiver<u64>,
    pub storage: Arc<MemoryStorage>,
    pub events: Arc<RecordingSink>,
    pub protocol: Arc<GatedProtocol>,
    pub net_env: Arc<FakeNetEnv>,
    pub credentials: Arc<MemoryCredentials>,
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
    /// The clock's wakes; a clock the test moves itself reports none.
    pub woke: watch::Receiver<u64>,
    pub net_env: Arc<FakeNetEnv>,
    pub credentials: Arc<MemoryCredentials>,
}

impl Default for Setup {
    fn default() -> Self {
        let clock = Arc::new(PausedClock::default());
        Self {
            state: Arc::default(),
            storage: Arc::new(
                MemoryStorage::default()
                    .with_folder(folder())
                    .with_folder(folder().join("elsewhere")),
            ),
            settings: settings(),
            layers: Layers::default(),
            woke: clock.woke(),
            clock,
            net_env: Arc::default(),
            credentials: Arc::default(),
        }
    }
}

impl Setup {
    /// The default setup on `clock`.
    pub fn on_clock(clock: Arc<PausedClock>) -> Self {
        Self {
            woke: clock.woke(),
            clock,
            ..Self::default()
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
        let state = setup.state.clone();
        Self::try_start_over(setup, protocol, state).await
    }

    /// Like [`Fixture::start_with`], storing through `port`, which should
    /// keep its records in the setup's state.
    pub async fn start_over(setup: Setup, protocol: GatedProtocol, port: Arc<dyn StatePort>) -> Self {
        Self::try_start_over(setup, protocol, port)
            .await
            .expect("engine starts")
    }

    async fn try_start_over(
        setup: Setup,
        protocol: GatedProtocol,
        port: Arc<dyn StatePort>,
    ) -> Result<Self, AppError> {
        let Setup {
            state,
            storage,
            settings,
            layers,
            clock,
            woke,
            net_env,
            credentials,
        } = setup;
        let events = Arc::new(RecordingSink::default());
        let protocol = Arc::new(protocol);
        let ports = Ports {
            plugins: std::sync::Arc::new(bw_testkit::fakes::NoPlugins::default()),
            state: port,
            storage: storage.clone(),
            protocols: vec![protocol.clone()],
            clock,
            events: events.clone(),
            net_env: net_env.clone(),
            verifiers: vec![Arc::new(FnvVerifier::default())],
            credentials: credentials.clone(),
            random: Arc::new(bw_testkit::fakes::SeededRandom::default()),
        };
        let engine = Engine::start(ports, settings, layers).await?;
        Ok(Self {
            engine,
            state,
            woke,
            storage,
            events,
            protocol,
            net_env,
            credentials,
        })
    }

    /// An engine whose streams fail at `rule`'s break, over `protocol`.
    pub async fn start_breaking(setup: Setup, protocol: GatedProtocol, rule: Break) -> (Self, Arc<Breaking>) {
        let state = setup.state.clone();
        Self::start_breaking_on(setup, protocol, rule, state).await
    }

    /// Like [`Fixture::start_breaking`], storing through `state`, which
    /// should keep its records in the setup's.
    pub async fn start_breaking_on(
        setup: Setup,
        protocol: GatedProtocol,
        rule: Break,
        state: Arc<dyn StatePort>,
    ) -> (Self, Arc<Breaking>) {
        let protocol = Arc::new(protocol);
        let breaking = Arc::new(Breaking::new(Arc::clone(&protocol), rule));
        let events = Arc::new(RecordingSink::default());
        let ports = Ports {
            plugins: std::sync::Arc::new(bw_testkit::fakes::NoPlugins::default()),
            state,
            storage: setup.storage.clone(),
            protocols: vec![breaking.clone()],
            clock: setup.clock,
            events: events.clone(),
            net_env: setup.net_env.clone(),
            verifiers: vec![Arc::new(FnvVerifier::default())],
            credentials: setup.credentials.clone(),
            random: Arc::new(bw_testkit::fakes::SeededRandom::default()),
        };
        let engine = Engine::start(ports, setup.settings, setup.layers)
            .await
            .expect("engine starts");
        let fixture = Self {
            engine,
            state: setup.state,
            woke: setup.woke,
            storage: setup.storage,
            events,
            protocol,
            net_env: setup.net_env,
            credentials: setup.credentials,
        };
        (fixture, breaking)
    }

    /// Every change the engine's fakes report: commits, events, streams,
    /// and the engine's timers.
    pub fn watch(&self) -> Watch {
        Watch::new(vec![
            self.state.commits(),
            self.events.published(),
            self.protocol.changes(),
            self.woke.clone(),
        ])
    }

    /// Waits until the job satisfies `condition`.
    pub async fn wait_for(&self, id: JobId, condition: impl Fn(&JobRecord) -> bool) -> JobRecord {
        let look = async || {
            let job = self.engine.job(id).await.expect("job exists");
            if condition(&job) {
                Ok(job)
            } else {
                Err(format!("{job:?}"))
            }
        };
        self.watch().until("the job get there", look).await
    }

    /// What the job's log holds, oldest first.
    pub async fn logged(&self, id: JobId) -> Vec<LogEvent> {
        let log = self.engine.job_and_log(id, None).await.expect("log").1;
        log.entries.into_iter().map(|logged| logged.entry.event).collect()
    }

    pub async fn wait_for_state(&self, id: JobId, state: State) -> JobRecord {
        self.wait_for(id, |job| job.state == state).await
    }

    /// Waits until `condition` holds.
    pub async fn until(&self, what: &str, condition: impl Fn() -> bool) {
        let look = async || {
            if condition() {
                Ok(())
            } else {
                Err("nothing".to_owned())
            }
        };
        self.watch().until(what, look).await;
    }
}
