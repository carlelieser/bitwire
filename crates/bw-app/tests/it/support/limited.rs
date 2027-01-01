//! Each wait ends on an event, and the paused time it ended at is what the
//! test measures.

use std::sync::Arc;
use std::time::Duration;

use bw_app::{AddJob, Engine, Layers, Ports, Settings, Tuning};
use bw_core::ids::{JobId, QueueId};
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::ports::JobRecord;
use bw_testkit::fakes::{
    FakeNetEnv, FnvVerifier, MemoryCredentials, MemoryState, MemoryStorage, PausedClock,
};
use tokio::time::Instant;

use super::flowing::Flowing;
use super::gated_state::GatedState;
use super::verifying::{Events, storage};
use super::{folder, within};

pub struct Limited {
    pub engine: Engine,
    pub protocol: Arc<Flowing>,
    pub storage: Arc<MemoryStorage>,
    pub state: Arc<MemoryState>,
    pub events: Arc<Events>,
    port: Arc<GatedState>,
}

struct Parts {
    protocol: Arc<Flowing>,
    storage: Arc<MemoryStorage>,
    port: Arc<GatedState>,
}

impl Parts {
    async fn start(self, settings: Settings) -> Limited {
        let events = Arc::new(Events::default());
        let ports = Ports {
            plugins: std::sync::Arc::new(bw_testkit::fakes::NoPlugins::default()),
            state: self.port.clone(),
            storage: self.storage.clone(),
            protocols: vec![self.protocol.clone()],
            clock: Arc::new(PausedClock::default()),
            events: events.clone(),
            net_env: Arc::new(FakeNetEnv::default()),
            verifiers: vec![Arc::new(FnvVerifier::default())],
            credentials: Arc::new(MemoryCredentials::default()),
            random: Arc::new(bw_testkit::fakes::SeededRandom::default()),
            trackers: Arc::new(bw_testkit::fakes::FakeTracker::default()),
            drives: Arc::new(bw_testkit::fakes::FakeDrives::default()),
            instance: bw_testkit::fakes::TEST_INSTANCE,
            data_dir: None,
        };
        let engine = Engine::start(ports, settings, Layers::default())
            .await
            .expect("engine starts");
        Limited {
            engine,
            state: Arc::clone(&self.port.inner),
            protocol: self.protocol,
            storage: self.storage,
            events,
            port: self.port,
        }
    }
}

pub fn settings(connections: usize) -> Settings {
    Settings {
        connections_per_job: connections,
        min_segment: 64 * 1024,
        checkpoint_interval: Duration::from_secs(1),
        tuning: Tuning {
            endgame_permille: 0,
            ..Tuning::default()
        },
        ..super::settings()
    }
}

impl Limited {
    pub async fn start(protocol: Flowing, settings: Settings) -> Self {
        let state = Arc::new(GatedState::new(Arc::new(MemoryState::default())));
        Self::start_over(protocol, settings, state).await
    }

    pub async fn start_over(protocol: Flowing, settings: Settings, port: Arc<GatedState>) -> Self {
        let parts = Parts {
            protocol: Arc::new(protocol),
            storage: storage(),
            port,
        };
        parts.start(settings).await
    }

    pub async fn restarted(self, settings: Settings) -> Self {
        self.engine.stop().await;
        let parts = Parts {
            protocol: self.protocol,
            storage: self.storage,
            port: self.port,
        };
        parts.start(settings).await
    }

    pub async fn add(&self, url: &str, queue: Option<QueueId>) -> JobId {
        let add = AddJob {
            input: Locator::parse(url).expect("fixture URL"),
            directory: None,
            queue,
        };
        self.engine.add(add).await.expect("add").id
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
        within(search).await.expect("the job got there")
    }

    pub async fn completed(&self, id: JobId, url: &str) -> Instant {
        let job = self.until(id, |job| job.status.state == State::Complete).await;
        let file = self.storage.file(&folder().join(&job.source.name));
        assert_eq!(
            file.as_deref(),
            Some(&self.protocol.body(url)[..]),
            "{url} is whole"
        );
        Instant::now()
    }

    pub async fn delivered(&self, bytes: u64) -> Instant {
        let mut delivered = self.protocol.delivered();
        let reached = within(delivered.wait_for(|sent| *sent >= bytes)).await;
        assert!(reached.is_some(), "the server never sent {bytes} bytes");
        Instant::now()
    }
}

impl Limited {
    pub async fn stopped(&self) {
        self.streams_stopped(1).await;
    }

    pub async fn streams_stopped(&self, streams: u64) {
        let mut stopped = self.protocol.stopped();
        let reached = within(stopped.wait_for(|times| *times >= streams)).await;
        assert!(reached.is_some(), "{streams} streams never reached the gate");
    }
}

/// `bytes` over `elapsed` is within 3% of `limit`, the accuracy a limit
/// promises.
pub fn assert_rate(bytes: u64, elapsed: Duration, limit: u64) {
    let expected = Duration::from_secs_f64(bytes as f64 / limit as f64);
    let off = elapsed.abs_diff(expected);
    assert!(
        off * 100 <= expected * 3,
        "{bytes} bytes took {elapsed:?}; at {limit} B/s they take {expected:?}"
    );
}
