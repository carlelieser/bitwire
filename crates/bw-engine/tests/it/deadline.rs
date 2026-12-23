//! The helper that moves a manual clock past a lookup's deadline, against
//! a lookup whose task is held until the test lets it run: the order the
//! threads of a loaded machine may give.

use std::pin::pin;
use std::sync::Arc;
use std::time::Duration;

use bw_core::ports::ClockPort;
use bw_core::time::Timestamp;
use bw_testkit::fakes::ManualClock;
use tokio::sync::oneshot;

use crate::support::deadline::{Deadline, poll_once};

const LENGTH: Duration = Duration::from_secs(2);

fn clock() -> Arc<ManualClock> {
    Arc::new(ManualClock::new(Timestamp(1_700_000_000)))
}

/// A lookup that gives `"late"` once its task, held until `release`, has
/// slept on the clock for the deadline.
fn held_lookup(
    clock: &Arc<ManualClock>,
    release: oneshot::Receiver<()>,
) -> impl Future<Output = &'static str> {
    let clock = clock.clone();
    let task = tokio::spawn(async move {
        release.await.expect("released");
        clock.sleep(LENGTH).await;
        "late"
    });
    async move { task.await.expect("the lookup task") }
}

#[tokio::test(start_paused = true)]
async fn the_clock_stays_put_until_the_lookup_sleeps_on_it() {
    let clock = clock();
    let deadline = Deadline {
        clock: &clock,
        length: LENGTH,
    };
    let (release, held) = oneshot::channel();
    let mut passing = pin!(deadline.passes(held_lookup(&clock, held), std::future::ready(())));

    assert!(poll_once(&mut passing).await.is_pending());
    assert_eq!(
        clock.elapsed(),
        Duration::ZERO,
        "the clock moved under a held task"
    );
    release.send(()).expect("the task waits");

    assert_eq!(passing.await, "late");
    assert_eq!(clock.elapsed(), LENGTH);
}

#[tokio::test(start_paused = true)]
#[should_panic(expected = "the lookup ended before the test was ready")]
async fn a_lookup_that_ends_at_once_is_not_one_that_waits() {
    let clock = clock();
    let deadline = Deadline {
        clock: &clock,
        length: LENGTH,
    };

    deadline
        .passes(std::future::ready(()), std::future::ready(()))
        .await;
}

#[tokio::test(start_paused = true)]
#[should_panic(expected = "the lookup went on past its deadline")]
async fn a_lookup_that_ignores_its_deadline_fails() {
    let clock = clock();
    let deadline = Deadline {
        clock: &clock,
        length: LENGTH,
    };
    let ignoring = {
        let clock = clock.clone();
        async move {
            let mut sleep = pin!(clock.sleep(LENGTH));
            let _ = poll_once(&mut sleep).await;
            std::future::pending::<()>().await;
        }
    };

    deadline.passes(ignoring, std::future::ready(())).await;
}
