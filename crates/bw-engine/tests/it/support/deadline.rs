//! Moving a manual clock past the deadline a lookup waits for, once the
//! lookup waits on it.

use std::future::Future;
use std::pin::{Pin, pin};
use std::task::Poll;
use std::time::Duration;

use bw_testkit::fakes::ManualClock;

use super::UNTIL_BOUND;

/// A deadline of `length` on `clock`, which a lookup waits for with one
/// sleep of that length.
pub struct Deadline<'a> {
    pub clock: &'a ManualClock,
    pub length: Duration,
}

impl Deadline<'_> {
    /// What `lookup` gives once the clock passes its deadline. The clock
    /// moves only after `ready` completes and the lookup sleeps on the
    /// clock for the deadline: no thread schedule decides whether the
    /// sleep is there to wake. The test fails if the lookup ends before
    /// that, or goes on past the deadline.
    pub async fn passes<T>(&self, lookup: impl Future<Output = T>, ready: impl Future<Output = ()>) -> T {
        let mut lookup = pin!(lookup);
        let length = self.length;
        let sleeping = self
            .clock
            .sleeping(|sleeper| sleeper.due - sleeper.started == length);
        tokio::select! {
            biased;
            _ = &mut lookup => panic!("the lookup ended before the test was ready"),
            waited = tokio::time::timeout(UNTIL_BOUND, async { tokio::join!(sleeping, ready) }) => {
                assert!(waited.is_ok(), "the lookup never slept for its deadline");
            }
        }
        self.clock.advance(length);
        match tokio::time::timeout(UNTIL_BOUND, lookup).await {
            Ok(found) => found,
            Err(_) => panic!("the lookup went on past its deadline"),
        }
    }
}

/// Polls `future` once, and gives what it yields if it is ready.
pub async fn poll_once<F: Future>(future: &mut Pin<&mut F>) -> Poll<F::Output> {
    std::future::poll_fn(|context| Poll::Ready(future.as_mut().poll(context))).await
}
