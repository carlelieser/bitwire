//! A finished job's history, as the retention tests drive it: an engine
//! on a manual clock, so each pass runs at a moment the test picks and ends
//! where its next timer is set; the wall clock can be set apart from it,
//! and the machine put to sleep.

use std::sync::atomic::{AtomicU64, Ordering};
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

pub const START: i64 = 1_700_000_000;
pub const DAY: i64 = 86_400;
pub const EVERY: Duration = Duration::from_secs(900);
pub const PAUSE: Duration = Duration::from_secs(1);
const MINUTE: Duration = Duration::from_secs(60);
pub const SEEN: &str = "history.seen";

pub struct History {
    pub fixture: Fixture,
    pub clock: Arc<ManualClock>,
    /// The real time the machine started at, the clock's start.
    started: i64,
    policy: Retention,
    batch: usize,
    mark: Duration,
    next: AtomicU64,
    /// The engine's log from its start.
    log: Mutex<broadcast::Receiver<String>>,
    /// The jobs [`Begin::unaged`] stored, in their order.
    pub unaged: Vec<JobId>,
}

/// How a history's engine starts.
pub struct Begin {
    pub setup: Setup,
    pub policy: Retention,
    pub batch: usize,
    /// How often the running time watched is stored between passes.
    pub mark: Duration,
    /// The real time the machine starts at.
    pub started: i64,
    /// How many seconds the wall clock reads off from the start.
    pub skew: i64,
    /// What `history.seen` holds as the engine starts; `None` leaves the
    /// store as it is.
    pub seen: Option<String>,
    /// What the engine stores through, over the setup's state; the state itself when `None`.
    pub port: Option<Arc<dyn StatePort>>,
    /// The completion times of complete jobs stored before the engine
    /// first starts, not yet ageing, as an upgrade leaves them.
    pub unaged: Vec<i64>,
}

impl Begin {
    /// The engine started before, on time, with nothing else stored.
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

    /// A history whose engine stores through a [`GatedState`].
    pub async fn gated(policy: Retention) -> (Self, Arc<GatedState>) {
        Self::gated_from(Begin::new(policy)).await
    }

    /// As `begin`, the engine storing through a [`GatedState`] over a new
    /// store.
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
        let clock = Arc::new(ManualClock::new(Timestamp(begin.started)));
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
            clock: clock.clone(),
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
        let history = Self {
            fixture,
            clock,
            started: begin.started,
            policy: begin.policy,
            batch: begin.batch,
            mark: begin.mark,
            next: AtomicU64::new(10),
            log,
            unaged,
        };
        history.finished_pass(Duration::ZERO).await;
        history
    }

    /// Stops the engine, and starts another on the same store once the
    /// machine was off for `off`, its wall clock `skew` seconds off as it
    /// starts. Ids the next seeds take go on from this history's.
    pub async fn restart(self, off: Duration, skew: i64) -> Self {
        self.fixture.engine.stop().await;
        self.start_again(off, skew).await
    }

    /// As [`Self::restart`], with no stop: the engine ends as a crash
    /// ends it, keeping only what it stored before.
    pub async fn restart_after_crash(self, off: Duration, skew: i64) -> Self {
        self.start_again(off, skew).await
    }

    async fn start_again(self, off: Duration, skew: i64) -> Self {
        let setup = Setup {
            state: Arc::clone(&self.fixture.state),
            storage: Arc::clone(&self.fixture.storage),
            ..Setup::default()
        };
        let begin = Begin {
            setup,
            batch: self.batch,
            mark: self.mark,
            started: self.now() + i64::try_from(off.as_secs()).expect("seconds"),
            skew,
            seen: None,
            ..Begin::new(self.policy)
        };
        let next = self.next.load(Ordering::SeqCst);
        let unaged = self.unaged.clone();
        drop(self);
        let mut restarted = Self::begin(begin).await;
        restarted.next.store(next, Ordering::SeqCst);
        restarted.unaged = unaged;
        restarted
    }

    /// The real time now, whatever the wall clock reads.
    pub fn now(&self) -> i64 {
        let since = i64::try_from(self.clock.since_boot().as_secs()).expect("seconds");
        self.started + since
    }

    /// What the store holds under the engine mark `key`.
    pub async fn mark(&self, key: &str) -> Option<String> {
        self.fixture.state.setting(key).await.expect("read")
    }

    /// Waits for the pass or mark that began `at` after the clock's start
    /// to end: it sets its next timer, for the next pass, the end of a
    /// hold, or the next mark, a minute or more away; no other timer of
    /// the engine's is that long.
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
