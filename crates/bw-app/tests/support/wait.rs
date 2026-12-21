//! Waits that end on a change a fake reports, bounded in paused time.
//!
//! Tokio's paused clock moves only once every task waits, so the bound
//! passes only when nothing but time is left to happen: however slow the
//! runner, a wait that would end does end first.

use std::future::{Future, poll_fn};
use std::task::Poll;
use std::time::Duration;

use tokio::sync::watch;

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

/// The changes a test looks again after.
pub struct Watch(Vec<watch::Receiver<u64>>);

impl Watch {
    pub fn new(sources: Vec<watch::Receiver<u64>>) -> Self {
        Self(sources)
    }

    /// Looks with `look` now and after every change, until it finds
    /// something; `look` describes what it saw when it finds nothing.
    pub async fn until<T>(&mut self, what: &str, mut look: impl AsyncFnMut() -> Result<T, String>) -> T {
        let mut seen = String::new();
        let search = async {
            loop {
                self.mark_seen();
                match look().await {
                    Ok(found) => return found,
                    Err(last) => seen = last,
                }
                self.changed().await;
            }
        };
        match within(search).await {
            Some(found) => found,
            None => panic!("never saw {what}; last seen {seen}"),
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
