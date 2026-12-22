//! `history.countExpired` (FEATURES F-3.4): what a new `history.retention`
//! would remove, counted without removing, for the confirmation that asks
//! before the setting changes.

mod support;

use bw_app::AppError;
use bw_core::retention::{Retention, RetentionRule};
use support::history::{EVERY, History};

#[tokio::test(start_paused = true)]
async fn the_count_is_what_the_value_would_remove_and_nothing_goes() {
    let history = History::start(Retention::Forever, 100).await;
    let ids = [
        history.complete(50).await,
        history.complete(40).await,
        history.complete(1).await,
    ];
    let engine = &history.fixture.engine;

    let counts = [
        engine.count_expired("30d").await.expect("count"),
        engine.count_expired("1 item").await.expect("count"),
        engine.count_expired("2 items").await.expect("count"),
        engine.count_expired("100d").await.expect("count"),
        engine.count_expired("forever").await.expect("count"),
    ];
    history.pass_after(EVERY).await;

    assert_eq!(counts, [2, 2, 1, 0, 0]);
    for id in ids {
        assert!(history.is_listed(id).await, "{id} stays");
    }
}

#[tokio::test(start_paused = true)]
async fn a_value_that_is_not_a_policy_is_refused_by_its_rule() {
    let history = History::start(Retention::Forever, 100).await;

    let refused = history.fixture.engine.count_expired("soon").await;

    assert!(
        matches!(refused, Err(AppError::Retention(RetentionRule::NotARetention))),
        "{refused:?}"
    );
}
