//! A finished job's history, as the retention tests drive it: an engine
//! on a manual clock, so each pass runs at a moment the test picks and ends
//! where its next timer is set; the wall clock can be moved apart from it.

use std::sync::Arc;
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use bw_app::{Pace, Settings};
use bw_core::api::settings::SettingsPatch;
use bw_core::ids::JobId;
use bw_core::job::State;
use bw_core::ports::{ClockPort, StatePort, StateWrite};
use bw_core::retention::Retention;
use bw_core::time::Timestamp;
use bw_testkit::fakes::{ManualClock, Sleeper};

use super::{Fixture, GatedProtocol, Setup, active_job, settings, within};

pub const START: i64 = 1_700_000_000;
pub const DAY: i64 = 86_400;
pub const EVERY: Duration = Duration::from_secs(900);
pub const PAUSE: Duration = Duration::from_secs(1);
pub const SEEN: &str = "history.seen";

/// The manual clock with a wall time the test can set apart from it.
pub struct Skewed {
    pub inner: ManualClock,
    skew: AtomicI64,
}

#[async_trait]
impl ClockPort for Skewed {
    fn now(&self) -> Instant {
        self.inner.now()
    }

    fn wall(&self) -> Timestamp {
        Timestamp(self.inner.wall().0 + self.skew.load(Ordering::SeqCst))
    }

    fn since_boot(&self) -> Duration {
        self.inner.since_boot()
    }

    async fn sleep(&self, duration: Duration) {
        self.inner.sleep(duration).await;
    }
}

pub struct History {
    pub fixture: Fixture,
    pub clock: Arc<Skewed>,
    next: AtomicU64,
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
        Self::start_on(Setup::default(), policy, batch, 0).await
    }

    /// An engine whose wall clock is `skew` seconds off from the start.
    pub async fn start_on(setup: Setup, policy: Retention, batch: usize, skew: i64) -> Self {
        let clock = Arc::new(Skewed {
            inner: ManualClock::new(Timestamp(START)),
            skew: AtomicI64::new(skew),
        });
        let setup = Setup {
            clock: clock.clone(),
            settings: Settings {
                history_retention: policy,
                retention_pace: pace(batch),
                ..settings()
            },
            ..setup
        };
        let fixture = Fixture::start_with(setup, GatedProtocol::open()).await;
        let history = Self {
            fixture,
            clock,
            next: AtomicU64::new(10),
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
        let seen = within(self.clock.inner.sleeping(begun)).await;
        assert!(seen.is_some(), "no sleep of {length:?} began at {at:?}");
    }

    /// Moves time to `by` after its last move, and waits for the pass it wakes.
    pub async fn pass_after(&self, by: Duration) {
        let at = self.clock.inner.elapsed() + by;
        self.clock.inner.advance_to(at);
        self.finished_pass(at).await;
    }

    pub async fn seed(&self, state: State, completed: Option<i64>) -> JobId {
        let mut job = active_job(self.fixture.engine.default_queue());
        let id = JobId::from_parts(0, u128::from(self.next.fetch_add(1, Ordering::SeqCst)));
        job.id = id;
        job.state = state;
        job.completed_at = completed.map(Timestamp);
        let write = StateWrite::put_job(job);
        self.fixture.state.commit(vec![write]).await.expect("seed");
        id
    }

    /// A complete job that finished `days` days before the clock started.
    pub async fn complete(&self, days: i64) -> JobId {
        self.seed(State::Complete, Some(START - days * DAY)).await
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

    pub fn set_skew(&self, seconds: i64) {
        self.clock.skew.store(seconds, Ordering::SeqCst);
    }

    pub async fn seen(&self) -> Option<String> {
        self.fixture.state.setting(SEEN).await.expect("read")
    }
}
