use std::sync::Mutex;
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use bw_core::ports::ClockPort;
use bw_core::time::Timestamp;
use tokio::sync::watch;

use super::Changes;

const START_WALL: i64 = 1_700_000_000;

/// Reads at one paused instant past which a task is taken never to wait.
/// Paused time stands still while any task runs, so a task that never
/// waits, as two that keep waking each other do, would hang its test; the
/// clock ends the test's process instead, so it fails.
const SPINNING_READS: u64 = 20_000_000;

/// Tokio's clock, for tests that run with time paused: it moves only when
/// every task waits, straight to the next timer. Reports each sleep that
/// ends, so a test waiting on the engine looks again whenever one of the
/// engine's timers fires.
#[derive(Debug)]
pub struct PausedClock {
    origin: tokio::time::Instant,
    /// A wall time that moves only when set, when there is one.
    set_wall: Option<AtomicI64>,
    woke: Changes,
    /// How often the clock was read.
    reads: AtomicU64,
    /// The paused instant of the latest read, and the reads at it.
    standing: Mutex<(tokio::time::Instant, u64)>,
}

impl Default for PausedClock {
    fn default() -> Self {
        Self {
            origin: tokio::time::Instant::now(),
            set_wall: None,
            woke: Changes::default(),
            reads: AtomicU64::new(0),
            standing: Mutex::new((tokio::time::Instant::now(), 0)),
        }
    }
}

impl PausedClock {
    /// A clock whose wall time stays at `seconds` until set, so a test can
    /// say how many seconds pass between two steps.
    pub fn with_wall_at(seconds: i64) -> Self {
        Self {
            set_wall: Some(AtomicI64::new(seconds)),
            ..Self::default()
        }
    }

    pub fn set_wall(&self, seconds: i64) {
        let wall = self.set_wall.as_ref().expect("a clock made with_wall_at");
        wall.store(seconds, Ordering::SeqCst);
    }

    /// Sees every sleep that ends after this call.
    pub fn woke(&self) -> watch::Receiver<u64> {
        self.woke.subscribe()
    }

    /// How often the engine read the time: a count that keeps rising
    /// while every task should wait shows a task that never does.
    pub fn reads(&self) -> u64 {
        self.reads.load(Ordering::SeqCst)
    }

    /// Reports a sleep that a clock wrapping this one ended.
    pub fn report_wake(&self) {
        self.woke.report();
    }

    /// Counts a read at `now`, ending the process once a task looks never
    /// to wait (see [`SPINNING_READS`]).
    fn count_read(&self, now: tokio::time::Instant) {
        self.reads.fetch_add(1, Ordering::SeqCst);
        let mut standing = self.standing.lock().expect("clock lock");
        *standing = if standing.0 == now {
            (now, standing.1 + 1)
        } else {
            (now, 1)
        };
        if standing.1 > SPINNING_READS {
            eprintln!(
                "the clock was read {SPINNING_READS} times while paused time stood still: a task never waits"
            );
            std::process::abort();
        }
    }

    fn elapsed(&self) -> Duration {
        self.origin.elapsed()
    }
}

#[async_trait]
impl ClockPort for PausedClock {
    fn now(&self) -> Instant {
        let now = tokio::time::Instant::now();
        self.count_read(now);
        now.into_std()
    }

    fn wall(&self) -> Timestamp {
        if let Some(wall) = &self.set_wall {
            return Timestamp(wall.load(Ordering::SeqCst));
        }
        let seconds = i64::try_from(self.elapsed().as_secs()).expect("fits");
        Timestamp(START_WALL + seconds)
    }

    fn since_boot(&self) -> Duration {
        self.elapsed()
    }

    async fn sleep(&self, duration: Duration) {
        tokio::time::sleep(duration).await;
        self.report_wake();
    }
}
