//! An engine whose every request waits at a [`HeldHost`] until the test
//! answers it.

use std::sync::Arc;
use std::time::Duration;

use bw_app::{AddJob, Engine, Layers, Ports, Settings};
use bw_core::ids::JobId;
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_testkit::fakes::{
    FakeNetEnv, FnvVerifier, MemoryCredentials, MemoryState, MemoryStorage, RecordingSink, SeededRandom,
};

use super::held_host::{Held, HeldHost};
use super::{BLOCK, PausedClock, Watch, folder, idle, settings, settled};

pub struct Hosted {
    pub engine: Engine,
    pub server: Arc<HeldHost>,
    fakes: Fakes,
}

/// What the engine runs on, kept across a restart.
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
            state: self.state.clone(),
            storage: self.storage.clone(),
            protocols: vec![self.server.clone()],
            clock: self.clock.clone(),
            events: self.events.clone(),
            net_env: Arc::new(FakeNetEnv::default()),
            verifiers: vec![Arc::new(FnvVerifier::default())],
            credentials: Arc::new(MemoryCredentials::default()),
            random: self.random.clone(),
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

    /// Like [`Hosted::start`], drawing the engine's jitter from `seed`.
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

    /// Stops the engine and starts another with `settings` on the same
    /// state, folder, and server, as a quit and a relaunch do.
    pub async fn restart(&mut self, settings: Settings) {
        self.engine.stop().await;
        self.engine = Engine::start(self.fakes.ports(), settings, Layers::default())
            .await
            .expect("engine restarts");
    }

    /// Lets the engine do all it would do now, failing if it never waits.
    pub async fn settled(&self) {
        settled(&self.fakes.clock).await;
    }

    /// Adds `url` into a folder of its own.
    pub async fn add(&self, url: &str) -> JobId {
        let add = AddJob {
            input: Locator::parse(url).expect("test URL"),
            directory: Some(folder().join(url.replace(['/', ':'], "_"))),
            queue: None,
        };
        self.engine.add(add).await.expect("add").id
    }

    /// Starts a job on `url` and waits for its first range request,
    /// served its probe.
    pub async fn downloading(&self, url: &str) -> (JobId, Held) {
        let id = self.add(url).await;
        let probe = self.held_of(url).await;
        self.server.serve(probe.id);
        let range = self
            .held("a range request", |held| held.url == url && !held.is_probe)
            .await;
        (id, range)
    }

    /// Adds a job on `url` and lets it get as far as it can.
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

    /// Waits for the oldest held request `is_wanted` picks.
    pub async fn held(&self, what: &str, is_wanted: impl Fn(&Held) -> bool) -> Held {
        let look = async || {
            let held = self.server.held();
            let found = held.iter().find(|held| is_wanted(held)).cloned();
            found.ok_or_else(|| format!("{held:?}"))
        };
        self.watch().until(what, look).await
    }

    /// Waits for the oldest held request of `url`.
    pub async fn held_of(&self, url: &str) -> Held {
        self.held(url, |held| held.url == url).await
    }

    pub async fn wait_for_state(&self, id: JobId, is_there: impl Fn(&State) -> bool) {
        let look = async || {
            let job = self.engine.job(id).await.expect("job exists");
            if is_there(&job.state) {
                Ok(())
            } else {
                Err(format!("{:?}", job.state))
            }
        };
        self.watch().until("the job's state", look).await;
    }

    /// Serves every request, oldest first, until each of `ids` completes.
    pub async fn serve_until_complete(&self, ids: &[JobId]) {
        while let Some(id) = self.next_or_done(ids).await {
            self.server.serve(id);
        }
    }

    /// The oldest held request, or `None` once each of `ids` completed.
    async fn next_or_done(&self, ids: &[JobId]) -> Option<u64> {
        let look = async || {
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
            states.push(self.engine.job(*id).await.expect("job exists").state);
        }
        states
    }
}
