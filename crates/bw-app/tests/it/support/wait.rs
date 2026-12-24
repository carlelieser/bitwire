//! Waits that end on a change a fake reports, bounded in paused time.
//!
//! Tokio's paused clock moves only once every task waits, so the bound
//! passes only when nothing but time is left to happen: however slow the
//! runner, a wait that would end does end first.

use std::future::{Future, poll_fn};
use std::task::Poll;
use std::time::Duration;

use bw_testkit::fakes::PausedClock;
use tokio::sync::watch;
use tokio::task::{JoinError, JoinHandle};

/// Longer than any wait a test sets up.
pub const PATIENCE: Duration = Duration::from_secs(2 * 60 * 60);

/// Runs `future` to its end, or to [`PATIENCE`] of paused time.
pub async fn within<T>(future: impl Future<Output = T>) -> Option<T> {
    // Panics unless the test runs with `start_paused = true`.
    tokio::time::advance(Duration::ZERO).await;
    tokio::time::timeout(PATIENCE, future).await.ok()
}

/// Returns once every task waits for time or for the test, so the engine
/// has done all it would do now: paused time moves on only then.
pub async fn idle() {
    tokio::time::sleep(Duration::from_millis(1)).await;
}

/// Turns of the other tasks [`settled`] lets run before it gives up.
const SPINS: usize = 1_000;
/// Turns in a row with the clock unread that show every task waits.
const STILL: usize = 100;

/// [`idle`], failing rather than hanging when a task never waits: paused
/// time moves only once every task waits, so a task that runs on, as two
/// that keep waking each other do, would hold [`idle`] for ever. Every
/// such loop in the engine reads `clock` as it turns.
pub async fn settled(clock: &PausedClock) {
    still(clock).await;
    idle().await;
}

/// Returns once the other tasks leave `clock` unread for [`STILL`] turns in
/// a row, without moving paused time; fails past [`SPINS`] turns, as
/// [`settled`] does.
pub async fn still(clock: &PausedClock) {
    let mut unread = 0;
    for _ in 0..SPINS {
        let before = clock.reads();
        tokio::task::yield_now().await;
        unread = if clock.reads() == before { unread + 1 } else { 0 };
        if unread == STILL {
            return;
        }
    }
    panic!("a task kept running without waiting, past {SPINS} turns");
}

/// Waits for `task`, failing past [`PATIENCE`] of paused time or once a
/// task never waits; an error only when it was cancelled, as its panic
/// goes on in the test. Paused time moves a system whose tasks all wait
/// only by a timer, and the engine's timers all report to `clock`, so
/// looking again with [`still`] after each finds a task that starts to
/// spin.
pub async fn bounded<T>(clock: &PausedClock, mut task: JoinHandle<T>) -> Result<T, JoinError> {
    let mut woke = clock.woke();
    let waiting = async {
        loop {
            still(clock).await;
            tokio::select! {
                biased;
                done = &mut task => break done,
                changed = woke.changed() => changed.expect("the clock outlives the call"),
            }
        }
    };
    let Some(done) = within(waiting).await else {
        task.abort();
        panic!("a call on the engine ran past {PATIENCE:?}");
    };
    done.map_err(|error| match error.try_into_panic() {
        Ok(panic) => std::panic::resume_unwind(panic),
        Err(cancelled) => cancelled,
    })
}

/// The changes a test looks again after.
pub struct Watch(Vec<watch::Receiver<u64>>);

impl Watch {
    pub fn new(sources: Vec<watch::Receiver<u64>>) -> Self {
        Self(sources)
    }

    /// Looks with `look` now and after every change, until it finds
    /// something; `look` describes what it saw when it finds nothing.
    pub async fn until<T>(&mut self, what: &str, look: impl AsyncFnMut() -> Result<T, String>) -> T {
        self.until_within(what, usize::MAX, look).await
    }

    /// As [`Watch::until`], but gives up after `most` changes as well as
    /// after [`PATIENCE`], so a wait that keeps seeing changes and never
    /// what it waits for fails as soon as they run out.
    pub async fn until_within<T>(
        &mut self,
        what: &str,
        most: usize,
        mut look: impl AsyncFnMut() -> Result<T, String>,
    ) -> T {
        let mut seen = String::new();
        let search = async {
            for _ in 0..=most {
                self.mark_seen();
                match look().await {
                    Ok(found) => return Some(found),
                    Err(last) => seen = last,
                }
                self.changed().await;
            }
            None
        };
        match within(search).await.flatten() {
            Some(found) => found,
            None => panic!("never saw {what} within {most} changes; last seen {seen}"),
        }
    }

    fn mark_seen(&mut self) {
        for source in &mut self.0 {
            source.mark_unchanged();
        }
    }

    /// Returns once some source reports a change.
    async fn changed(&mut self) {
        let mut changes: Vec<_> = self
            .0
            .iter_mut()
            .map(|source| Box::pin(source.changed()))
            .collect();
        let change = poll_fn(|context| {
            let ready = changes
                .iter_mut()
                .find_map(|change| match change.as_mut().poll(context) {
                    Poll::Ready(result) => Some(result),
                    Poll::Pending => None,
                });
            ready.map_or(Poll::Pending, Poll::Ready)
        });
        change.await.expect("watched fakes outlive the wait");
    }
}
