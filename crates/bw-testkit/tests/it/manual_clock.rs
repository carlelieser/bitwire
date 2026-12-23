//! The manual clock wakes each sleep exactly when the test moves time to
//! its due time, and shows the sleeps still pending.

use std::future::{Future, poll_fn};
use std::pin::pin;
use std::task::Poll;
use std::time::Duration;

use bw_core::ports::ClockPort;
use bw_core::time::Timestamp;
use bw_testkit::fakes::{ManualClock, Sleeper};

const SECOND: Duration = Duration::from_secs(1);
const TICK: Duration = Duration::from_nanos(1);

fn clock() -> ManualClock {
    ManualClock::new(Timestamp(1_700_000_000))
}

/// Polls `future` once and reports whether it finished.
async fn is_done(future: &mut std::pin::Pin<&mut impl Future<Output = ()>>) -> bool {
    poll_fn(|context| Poll::Ready(future.as_mut().poll(context).is_ready())).await
}

#[tokio::test]
async fn a_sleep_ends_at_its_due_time_and_not_before() {
    let clock = clock();
    let mut sleep = pin!(clock.sleep(10 * SECOND));

    assert!(!is_done(&mut sleep).await);
    clock.advance(10 * SECOND - TICK);
    assert!(!is_done(&mut sleep).await);
    clock.advance(TICK);
    assert!(is_done(&mut sleep).await);
}

#[tokio::test]
async fn pending_sleeps_are_listed_until_they_end_or_are_dropped() {
    let clock = clock();
    clock.advance(SECOND);
    let mut first = pin!(clock.sleep(SECOND));
    assert!(!is_done(&mut first).await);
    {
        let mut second = pin!(clock.sleep(5 * SECOND));
        assert!(!is_done(&mut second).await);
        let started = SECOND;
        assert_eq!(
            clock.sleepers(),
            [
                Sleeper {
                    started,
                    due: 2 * SECOND
                },
                Sleeper {
                    started,
                    due: 6 * SECOND
                },
            ]
        );
    }
    assert_eq!(clock.sleepers().len(), 1);
    clock.advance(SECOND);
    assert!(is_done(&mut first).await);
    assert!(clock.sleepers().is_empty());
}

#[tokio::test]
async fn sleeping_returns_once_a_matching_sleep_begins() {
    let clock = std::sync::Arc::new(clock());
    let sleeper = tokio::spawn({
        let clock = std::sync::Arc::clone(&clock);
        async move { clock.sleep(3 * SECOND).await }
    });

    let found = clock.sleeping(|sleeper| sleeper.due == 3 * SECOND).await;
    clock.advance(3 * SECOND);
    sleeper.await.expect("sleep ends");

    assert_eq!(found.started, Duration::ZERO);
    assert_eq!(clock.elapsed(), 3 * SECOND);
    assert_eq!(clock.wall(), Timestamp(1_700_000_003));
}
