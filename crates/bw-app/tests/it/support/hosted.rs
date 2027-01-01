use std::sync::Arc;
use std::time::Duration;

use bw_app::{AddJob, Engine, Layers, Ports, Settings};
use bw_core::ids::JobId;
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_testkit::fakes::{
    FakeNetEnv, FnvVerifier, MemoryCredentials, MemoryState, MemoryStorage, RecordingSink, SeededRandom,
};
use tokio::task::{JoinError, JoinHandle};

use super::held_host::{Held, HeldHost};
use super::{BLOCK, PausedClock, Watch, bounded, folder, idle, settings, settled, still};

pub struct Hosted {
    pub engine: Engine,
    pub server: Arc<HeldHost>,
    fakes: Fakes,
}

struct Fakes {
    state: Arc<MemoryState>,
    storage: Arc<MemoryStorage>,
    server: Arc<HeldHost>,
    events: Arc<RecordingSink>,
    clock: Arc<PausedClock>,
    random: Arc<SeededRandom>,
}

impl Fakes {
    fn ports(&self) -> Ports {
        Ports {
            plugins: Arc::new(bw_testkit::fakes::NoPlugins::default()),
            state: self.state.clone(),
            storage: self.storage.clone(),
            protocols: vec![self.server.clone()],
            clock: self.clock.clone(),
            events: self.events.clone(),
            net_env: Arc::new(FakeNetEnv::default()),
            verifiers: vec![Arc::new(FnvVerifier::default())],
            credentials: Arc::new(MemoryCredentials::default()),
            random: self.random.clone(),
            trackers: Arc::new(bw_testkit::fakes::FakeTracker::default()),
            drives: Arc::new(bw_testkit::fakes::FakeDrives::default()),
            instance: bw_testkit::fakes::TEST_INSTANCE,
            data_dir: None,
        }
    }
}

/// Two connections per job over single-block ranges, under the given caps.
/// Checkpoints a second apart leave a stuck engine idle, so its test's
/// wait runs out of paused time at once.
pub fn capped(per_host: usize, global: usize) -> Settings {
    Settings {
        checkpoint_interval: Duration::from_secs(1),
        connections_per_job: 2,
        connections_per_host: per_host,
        connections_global: global,
        min_segment: BLOCK,
        ..settings()
    }
}

impl Hosted {
    pub async fn start(settings: Settings) -> Self {
        Self::seeded(settings, 0).await
    }

    pub async fn seeded(settings: Settings, seed: u64) -> Self {
        let fakes = Fakes {
            state: Arc::new(MemoryState::default()),
            storage: Arc::new(MemoryStorage::default().with_folder(folder())),
            server: Arc::new(HeldHost::default()),
            events: Arc::new(RecordingSink::default()),
            clock: Arc::new(PausedClock::default()),
            random: Arc::new(SeededRandom::new(seed)),
        };
        let engine = Engine::start(fakes.ports(), settings, Layers::default())
            .await
            .expect("engine starts");
        Self {
            engine,
            server: fakes.server.clone(),
            fakes,
        }
    }

    /// The server forgets its quiet periods before the new engine starts,
    /// as the engine does.
    pub async fn restart(&mut self, settings: Settings) {
        let (ports, server) = (self.fakes.ports(), self.server.clone());
        self.engine = self
            .call(|engine| async move {
                engine.stop().await;
                server.forget_quiet();
                Engine::start(ports, settings, Layers::default()).await
            })
            .await
            .expect("engine restarts");
    }

    pub async fn call<T, F>(&self, call: impl FnOnce(Engine) -> F) -> T
    where
        T: Send + 'static,
        F: Future<Output = T> + Send + 'static,
    {
        let task = tokio::spawn(call(self.engine.clone()));
        self.join(task).await.expect("nothing cancels the call")
    }

    pub async fn join<T>(&self, task: JoinHandle<T>) -> Result<T, JoinError> {
        bounded(&self.fakes.clock, task).await
    }

    pub async fn pass(&self, time: Duration) {
        let passing = self.join(tokio::spawn(tokio::time::sleep(time)));
        passing.await.expect("nothing cancels the wait");
    }

    pub async fn settled(&self) {
        settled(&self.fakes.clock).await;
    }

    pub async fn add(&self, url: &str) -> JobId {
        let add = AddJob {
            input: Locator::parse(url).expect("test URL"),
            directory: Some(folder().join(url.replace(['/', ':'], "_"))),
            queue: None,
        };
        self.call(|engine| async move { engine.add(add).await })
            .await
            .expect("add")
            .id
    }

    pub async fn downloading(&self, url: &str) -> (JobId, Held) {
        let id = self.add(url).await;
        let probe = self.held_of(url).await;
        self.server.serve(probe.id);
        let range = self
            .held("a range request", |held| held.url == url && !held.is_probe)
            .await;
        (id, range)
    }

    pub async fn waiting(&self, url: &str) -> JobId {
        let id = self.add(url).await;
        self.wait_for_state(id, |state| *state == State::Starting).await;
        idle().await;
        id
    }

    fn watch(&self) -> Watch {
        Watch::new(vec![
            self.fakes.state.commits(),
            self.fakes.events.published(),
            self.server.changes(),
            self.fakes.clock.woke(),
        ])
    }

    pub async fn held(&self, what: &str, is_wanted: impl Fn(&Held) -> bool) -> Held {
        let look = async || {
            still(&self.fakes.clock).await;
            let held = self.server.held();
            let found = held.iter().find(|held| is_wanted(held)).cloned();
            found.ok_or_else(|| format!("{held:?}"))
        };
        self.watch().until(what, look).await
    }

    pub async fn held_of(&self, url: &str) -> Held {
        self.held(url, |held| held.url == url).await
    }

    pub async fn wait_for_state(&self, id: JobId, is_there: impl Fn(&State) -> bool) {
        let look = async || {
            let job = self.engine.job(id).await.expect("job exists");
            if is_there(&job.status.state) {
                Ok(())
            } else {
                Err(format!("{:?}", job.status.state))
            }
        };
        self.watch().until("the job's state", look).await;
    }

    pub async fn serve_until_complete(&self, ids: &[JobId]) {
        while let Some(id) = self.next_or_done(ids).await {
            self.server.serve(id);
        }
    }

    async fn next_or_done(&self, ids: &[JobId]) -> Option<u64> {
        let look = async || {
            still(&self.fakes.clock).await;
            if let Some(held) = self.server.held().first() {
                return Ok(Some(held.id));
            }
            let states = self.states(ids).await;
            let is_done = states.iter().all(|state| *state == State::Complete);
            if is_done {
                Ok(None)
            } else {
                Err(format!("{states:?}"))
            }
        };
        self.watch().until("a request or every job complete", look).await
    }

    pub async fn states(&self, ids: &[JobId]) -> Vec<State> {
        let mut states = Vec::new();
        for id in ids {
            states.push(self.engine.job(*id).await.expect("job exists").status.state);
        }
        states
    }
}
