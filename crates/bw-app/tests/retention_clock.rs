//! `history.retention` (FEATURES F-3.4) under a wall clock that is wrong:
//! the history ages by the time the engine trusts.

mod support;

use std::sync::Arc;

use bw_core::retention::Retention;
use support::Setup;
use support::history::{DAY, EVERY, History, START};

#[tokio::test(start_paused = true)]
async fn a_wall_clock_set_far_forward_does_not_age_the_history_at_once() {
    let history = History::start(Retention::Days(30), 100).await;
    let young = history.complete(1).await;
    history.set_skew(365 * DAY);

    history.pass_after(EVERY).await;

    assert!(history.is_listed(young).await);
    let believed = START + 900 + 3_600;
    assert_eq!(history.seen().await, Some(believed.to_string()));
}

#[tokio::test(start_paused = true)]
async fn a_wall_clock_set_back_keeps_the_history() {
    let history = History::start(Retention::Days(30), 100).await;
    let old = history.complete(40).await;
    history.set_skew(-400 * DAY);

    history.pass_after(EVERY).await;

    assert!(history.is_listed(old).await);
}

#[tokio::test(start_paused = true)]
async fn a_restart_does_not_believe_a_date_set_forward_while_off() {
    let first = History::start(Retention::Days(30), 100).await;
    let young = first.complete(29).await;
    let setup = Setup {
        state: Arc::clone(&first.fixture.state),
        storage: Arc::clone(&first.fixture.storage),
        ..Setup::default()
    };
    drop(first.fixture);

    let second = History::start_on(setup, Retention::Days(30), 100, 365 * DAY).await;

    assert!(second.is_listed(young).await);
}
