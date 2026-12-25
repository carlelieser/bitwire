//! The retention tests' engine runs on a manual clock, so each pass runs
//! at a moment the test picks; the wall clock can be set apart from it.

use std::sync::atomic::AtomicU64;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bw_app::{Pace, Settings};
use bw_core::ids::JobId;
use bw_core::ports::{ClockPort, StatePort, StateWrite};
use bw_core::retention::Retention;
use bw_core::time::Timestamp;
use bw_testkit::fakes::{ManualClock, MemoryState, Sleeper};
use tokio::sync::broadcast;

use super::gated_state::GatedState;
use super::{Fixture, GatedProtocol, Setup, settings, within};

mod jobs;
mod reading_clock;
mod restart;

use reading_clock::ReadingClock;

pub const START: i64 = 1_700_000_000;
pub const DAY: i64 = 86_400;
pub const EVERY: Duration = Duration::from_secs(900);
pub const PAUSE: Duration = Duration::from_secs(1);
const MINUTE: Duration = Duration::from_secs(60);
pub const SEEN: &str = "history.seen";

pub struct History {
    pub fixture: Fixture,
    pub clock: Arc<ManualClock>,
    reading: Arc<ReadingClock>,
    started: i64,
    batch: usize,
    mark: Duration,
    next: AtomicU64,
    log: Mutex<broadcast::Receiver<String>>,
    pub unaged: Vec<JobId>,
}

pub struct Begin {
    pub setup: Setup,
    pub policy: Retention,
    pub batch: usize,
    pub mark: Duration,
    pub started: i64,
    pub skew: i64,
    /// What `history.seen` holds as the engine starts; `None` leaves the
    /// store as it is.
    pub seen: Option<String>,
    pub port: Option<Arc<dyn StatePort>>,
    pub unaged: Vec<i64>,
}

impl Begin {
    pub fn new(policy: Retention) -> Self {
        Self {
            setup: Setup::default(),
            policy,
            batch: 100,
            mark: EVERY,
            started: START,
            skew: 0,
            seen: Some(START.to_string()),
            port: None,
            unaged: Vec::new(),
        }
    }
}

fn pace(batch: usize, mark: Duration) -> Pace {
    Pace {
        every: EVERY,
        batch,
        pause: PAUSE,
        ageing_batch: u32::try_from(batch).expect("a batch"),
        mark,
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

    pub async fn gated(policy: Retention) -> (Self, Arc<GatedState>) {
        Self::gated_from(Begin::new(policy)).await
    }

    pub async fn gated_from(begin: Begin) -> (Self, Arc<GatedState>) {
        let state = Arc::new(MemoryState::default());
        let gated = Arc::new(GatedState::new(state.clone()));
        let history = Self::begin(Begin {
            setup: Setup {
                state,
                ..Setup::default()
            },
            port: Some(gated.clone()),
            ..begin
        })
        .await;
        (history, gated)
    }

    pub async fn begin(begin: Begin) -> Self {
        let history = Self::launch(begin).await;
        history.finished_pass(Duration::ZERO).await;
        history
    }

    pub async fn launch(begin: Begin) -> Self {
        let clock = Arc::new(ManualClock::new(Timestamp(begin.started)));
        let reading = Arc::new(ReadingClock::new(clock.clone()));
        clock.set_wall_skew(begin.skew);
        if let Some(value) = begin.seen {
            let seen = StateWrite::PutSetting {
                key: SEEN.to_owned(),
                value,
            };
            begin.setup.state.commit(vec![seen]).await.expect("seen");
        }
        let unaged = jobs::store_unaged(begin.setup.state.as_ref(), &begin.unaged).await;
        let setup = Setup {
            clock: reading.clone(),
            settings: Settings {
                history_retention: begin.policy,
                retention_pace: pace(begin.batch, begin.mark),
                ..settings()
            },
            ..begin.setup
        };
        let port = begin.port.unwrap_or_else(|| setup.state.clone());
        let fixture = Fixture::start_over(setup, GatedProtocol::open(), port).await;
        // Subscribed before the first pass, which runs once the test yields.
        let log = Mutex::new(fixture.engine.warnings());
        Self {
            fixture,
            clock,
            reading,
            started: begin.started,
            batch: begin.batch,
            mark: begin.mark,
            next: AtomicU64::new(10),
            log,
            unaged,
        }
    }

    pub fn now(&self) -> i64 {
        let since = i64::try_from(self.clock.since_boot().as_secs()).expect("seconds");
        self.started + since
    }

    pub async fn mark(&self, key: &str) -> Option<String> {
        self.fixture.state.setting(key).await.expect("read")
    }

    /// Waits for the pass or mark that began `at` after the clock's start to
    /// set its next timer, a minute or more away; no other engine timer is
    /// that long.
    pub async fn finished_pass(&self, at: Duration) {
        let is_next = |sleeper: &Sleeper| {
            let length = sleeper.due.saturating_sub(sleeper.started);
            sleeper.started == at && length >= MINUTE
        };
        let seen = within(self.clock.sleeping(is_next)).await;
        assert!(seen.is_some(), "no pass or mark ended at {at:?}");
    }

    /// Waits until the pass and the marks due by now have run: every sleep
    /// of theirs, at least a minute long, is due later.
    pub async fn settled(&self) {
        let now = self.clock.elapsed();
        let is_later = |sleeper: &Sleeper| {
            let length = sleeper.due.saturating_sub(sleeper.started);
            sleeper.due > now && length >= MINUTE
        };
        let seen = within(self.clock.sleeping(is_later)).await;
        assert!(seen.is_some(), "nothing due by {now:?} ended");
    }

    pub async fn waits(&self, at: Duration, length: Duration) {
        let begun = |sleeper: &Sleeper| sleeper.started == at && sleeper.due == at + length;
        let seen = within(self.clock.sleeping(begun)).await;
        assert!(seen.is_some(), "no sleep of {length:?} began at {at:?}");
    }

    pub async fn pass_after(&self, by: Duration) {
        let at = self.clock.elapsed() + by;
        self.clock.advance_to(at);
        self.finished_pass(at).await;
    }

    pub async fn passes_until(&self, until: Duration) {
        while self.clock.elapsed() + EVERY <= until {
            self.pass_after(EVERY).await;
        }
    }

    pub fn warnings(&self) -> Vec<String> {
        let mut log = self.log.lock().expect("log");
        std::iter::from_fn(|| log.try_recv().ok()).collect()
    }

    pub fn set_skew(&self, seconds: i64) {
        self.clock.set_wall_skew(seconds);
    }

    pub fn readings(&self) -> u64 {
        self.reading.readings()
    }

    pub async fn seen(&self) -> Option<String> {
        self.fixture.state.setting(SEEN).await.expect("read")
    }
}
