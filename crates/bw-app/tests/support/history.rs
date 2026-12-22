//! A finished job's history, as the retention tests drive it: an engine
//! on a manual clock, so each pass runs at a moment the test picks and ends
//! where its next timer is set; the wall clock can be set apart from it,
//! and the machine put to sleep.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bw_app::{AddJob, Pace, Settings};
use bw_core::api::settings::SettingsPatch;
use bw_core::ids::JobId;
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::ports::{JobRecord, StatePort, StateWrite};
use bw_core::retention::Retention;
use bw_core::time::Timestamp;
use bw_testkit::fakes::{ManualClock, MemoryState, Sleeper};
use tokio::sync::broadcast;

use super::gated_state::GatedState;
use super::{Fixture, GatedProtocol, Setup, URL, active_job, settings, within};

pub const START: i64 = 1_700_000_000;
pub const DAY: i64 = 86_400;
pub const EVERY: Duration = Duration::from_secs(900);
pub const PAUSE: Duration = Duration::from_secs(1);
pub const SEEN: &str = "history.seen";

pub struct History {
    pub fixture: Fixture,
    pub clock: Arc<ManualClock>,
    next: AtomicU64,
    /// The engine's log from its start.
    log: Mutex<broadcast::Receiver<String>>,
}

/// How a history's engine starts.
pub struct Begin {
    pub setup: Setup,
    pub policy: Retention,
    pub batch: usize,
    /// How many seconds the wall clock reads off from the start.
    pub skew: i64,
    /// What `history.seen` holds as the engine starts; `None` leaves the
    /// store as it is.
    pub seen: Option<String>,
    /// What the engine stores through, over the setup's state; the state itself when `None`.
    pub port: Option<Arc<dyn StatePort>>,
}

impl Begin {
    /// The engine started before, on time, with nothing else stored.
    pub fn new(policy: Retention) -> Self {
        Self {
            setup: Setup::default(),
            policy,
            batch: 100,
            skew: 0,
            seen: Some(START.to_string()),
            port: None,
        }
    }
}

fn pace(batch: usize) -> Pace {
    Pace {
        every: EVERY,
        batch,
        pause: PAUSE,
    }
}

impl History {
    pub async fn start(policy: Retention, batch: usize) -> Self {
        Self::begin(Begin {
            batch,
            ..Begin::new(policy)
        })
        .await
    }

    /// A history whose engine stores through a [`GatedState`].
    pub async fn gated(policy: Retention) -> (Self, Arc<GatedState>) {
        let state = Arc::new(MemoryState::default());
        let gated = Arc::new(GatedState::new(state.clone()));
        let history = Self::begin(Begin {
            setup: Setup {
                state,
                ..Setup::default()
            },
            port: Some(gated.clone()),
            ..Begin::new(policy)
        })
        .await;
        (history, gated)
    }

    pub async fn begin(begin: Begin) -> Self {
        let clock = Arc::new(ManualClock::new(Timestamp(START)));
        clock.set_wall_skew(begin.skew);
        if let Some(value) = begin.seen {
            let seen = StateWrite::PutSetting {
                key: SEEN.to_owned(),
                value,
            };
            begin.setup.state.commit(vec![seen]).await.expect("seen");
        }
        let setup = Setup {
            clock: clock.clone(),
            settings: Settings {
                history_retention: begin.policy,
                retention_pace: pace(begin.batch),
                ..settings()
            },
            ..begin.setup
        };
        let port = begin.port.unwrap_or_else(|| setup.state.clone());
        let fixture = Fixture::start_over(setup, GatedProtocol::open(), port).await;
        // Subscribed before the first pass, which runs once the test yields.
        let log = Mutex::new(fixture.engine.warnings());
        let history = Self {
            fixture,
            clock,
            next: AtomicU64::new(10),
            log,
        };
        history.finished_pass(Duration::ZERO).await;
        history
    }

    /// Waits for the pass that began `at` after the clock's start to end:
    /// it sets its next timer.
    pub async fn finished_pass(&self, at: Duration) {
        self.waits(at, EVERY).await;
    }

    /// Waits until a sleep of `length` began `at` after the clock's start.
    pub async fn waits(&self, at: Duration, length: Duration) {
        let begun = |sleeper: &Sleeper| sleeper.started == at && sleeper.due == at + length;
        let seen = within(self.clock.sleeping(begun)).await;
        assert!(seen.is_some(), "no sleep of {length:?} began at {at:?}");
    }

    /// Moves time to `by` after its last move, and waits for the pass it wakes.
    pub async fn pass_after(&self, by: Duration) {
        let at = self.clock.elapsed() + by;
        self.clock.advance_to(at);
        self.finished_pass(at).await;
    }

    /// Moves time on a pass at a time while another fits before `until`.
    pub async fn passes_until(&self, until: Duration) {
        while self.clock.elapsed() + EVERY <= until {
            self.pass_after(EVERY).await;
        }
    }

    /// A job stored as one that completed before the completion order was
    /// kept: placed and aged by its completion time.
    pub async fn seed(&self, state: State, completed: Option<i64>) -> JobId {
        let mut job = active_job(self.fixture.engine.default_queue());
        let id = JobId::from_parts(0, u128::from(self.next.fetch_add(1, Ordering::SeqCst)));
        job.id = id;
        job.state = state;
        job.completed_at = completed.map(Timestamp);
        job.completion = completed.map(|at| u64::try_from(at).expect("after 1970"));
        job.ages_from = job.completed_at;
        let write = StateWrite::put_job(job);
        self.fixture.state.commit(vec![write]).await.expect("seed");
        id
    }

    /// A complete job that finished `days` days before the clock started.
    pub async fn complete(&self, days: i64) -> JobId {
        self.seed(State::Complete, Some(START - days * DAY)).await
    }

    /// A job the engine downloads to the end now, by the wall clock it reads.
    pub async fn download(&self) -> JobRecord {
        let add = AddJob {
            input: Locator::parse(URL).expect("URL"),
            directory: None,
            queue: None,
        };
        let id = self.fixture.engine.add(add).await.expect("add").id;
        self.fixture.wait_for_state(id, State::Complete).await
    }

    pub async fn is_listed(&self, id: JobId) -> bool {
        self.fixture.state.job(id).await.expect("read").is_some()
    }

    pub async fn listed(&self) -> usize {
        self.fixture.state.jobs(None).await.expect("jobs").len()
    }

    pub async fn patch(&self, text: &str) {
        let patch = SettingsPatch {
            history_retention: Some(text.to_owned()),
            ..SettingsPatch::default()
        };
        self.fixture.engine.patch_settings(&patch).await.expect("patch");
    }

    /// The warnings the engine logged since the last call.
    pub fn warnings(&self) -> Vec<String> {
        let mut log = self.log.lock().expect("log");
        std::iter::from_fn(|| log.try_recv().ok()).collect()
    }

    pub fn set_skew(&self, seconds: i64) {
        self.clock.set_wall_skew(seconds);
    }

    pub async fn seen(&self) -> Option<String> {
        self.fixture.state.setting(SEEN).await.expect("read")
    }
}
