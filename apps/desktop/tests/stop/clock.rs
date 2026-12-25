//! A clock that moves only when the test moves it, to the time something
//! waits for.

use std::future::Future;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use bw_core::ports::ClockPort;
use bw_core::time::Timestamp;
use tokio::sync::watch;

#[derive(Default)]
struct State {
    elapsed: Duration,
    /// When each sleep ends, counted from the start.
    sleepers: Vec<Duration>,
}

impl State {
    fn next_wake(&self) -> Option<Duration> {
        let waiting = self.sleepers.iter().copied();
        waiting.filter(|&wake| wake > self.elapsed).min()
    }
}

pub struct ManualClock {
    origin: Instant,
    state: watch::Sender<State>,
}

/// Unregisters a sleep that ended or was dropped.
struct Sleeper<'a> {
    state: &'a watch::Sender<State>,
    wake: Duration,
}

impl Drop for Sleeper<'_> {
    fn drop(&mut self) {
        self.state.send_modify(|state| {
            if let Some(index) = state.sleepers.iter().position(|&wake| wake == self.wake) {
                state.sleepers.swap_remove(index);
            }
        });
    }
}

impl ManualClock {
    pub fn new() -> Self {
        Self {
            origin: Instant::now(),
            state: watch::Sender::new(State::default()),
        }
    }

    pub fn elapsed(&self) -> Duration {
        self.state.borrow().elapsed
    }

    /// Waits until `count` sleeps on this clock are pending, so a test can
    /// move the clock only once a task on another thread has begun its own.
    #[allow(dead_code, reason = "the stop tests start no sleep on another thread")]
    pub async fn sleeping(&self, count: usize) {
        let mut state = self.state.subscribe();
        drop(state.wait_for(|state| state.sleepers.len() >= count).await);
    }

    /// Runs `work` to its end in this task. Whenever it is waiting while a
    /// sleep on this clock is pending, `before` sees the time the earliest
    /// one ends, and then the clock moves there. Nothing else moves it.
    pub async fn run<F: Future>(&self, work: F, mut before: impl FnMut(Duration)) -> F::Output {
        tokio::pin!(work);
        loop {
            tokio::select! {
                biased;
                done = &mut work => return done,
                wake = self.next_wake() => {
                    before(wake);
                    self.state.send_modify(|state| state.elapsed = wake);
                }
            }
        }
    }

    async fn next_wake(&self) -> Duration {
        let mut state = self.state.subscribe();
        let waiting = state.wait_for(|state| state.next_wake().is_some()).await;
        waiting.expect("the clock").next_wake().expect("a sleeper")
    }
}

#[async_trait]
impl ClockPort for ManualClock {
    fn now(&self) -> Instant {
        self.origin + self.elapsed()
    }

    fn wall(&self) -> Timestamp {
        let seconds = i64::try_from(self.elapsed().as_secs()).expect("fits");
        Timestamp(1_700_000_000 + seconds)
    }

    fn since_boot(&self) -> Duration {
        self.elapsed()
    }

    async fn sleep(&self, duration: Duration) {
        let mut wake = Duration::ZERO;
        self.state.send_modify(|state| {
            wake = state.elapsed + duration;
            state.sleepers.push(wake);
        });
        let _sleeper = Sleeper {
            state: &self.state,
            wake,
        };
        let mut state = self.state.subscribe();
        drop(state.wait_for(|state| state.elapsed >= wake).await);
    }
}
