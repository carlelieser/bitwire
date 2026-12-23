//! `history.countExpired` (FEATURES F-3.4): what a new `history.retention`
//! would remove, counted without removing, for the confirmation that asks
//! before the setting changes.

mod support;

use std::time::Duration;

use bw_app::AppError;
use bw_core::api::history::{CountExpiredResult, PendingExpiry};
use bw_core::job::State;
use bw_core::retention::{Retention, RetentionRule};
use support::history::{Begin, DAY, EVERY, History, PAUSE, START};

const HOUR: Duration = Duration::from_secs(3_600);

#[tokio::test(start_paused = true)]
async fn the_count_is_what_the_value_would_remove_and_nothing_goes() {
    let history = History::start(Retention::Forever, 100).await;
    let ids = [
        history.complete(50).await,
        history.complete(40).await,
        history.complete(1).await,
    ];
    let engine = &history.fixture.engine;

    let mut counts = Vec::new();
    for value in ["30d", "1 item", "2 items", "100d", "forever"] {
        counts.push(engine.count_expired(value).await.expect("count"));
    }
    history.pass_after(EVERY).await;

    // The start is watched: days say what goes once it is believed too.
    let now = |count| CountExpiredResult { count, pending: None };
    let watched = |count| CountExpiredResult {
        count,
        pending: Some(PendingExpiry {
            count,
            remaining_seconds: 3_600,
        }),
    };
    assert_eq!(counts, [watched(2), now(2), now(1), watched(0), now(0)]);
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

/// A start after two weeks off: the wall clock is watched, and days age by
/// the time last believed meanwhile. The count says what goes now and
/// what goes once the clock is believed, and the passes remove just that.
#[tokio::test(start_paused = true)]
async fn days_count_what_goes_now_and_once_a_watched_clock_is_believed() {
    let history = History::begin(Begin {
        seen: Some((START - 14 * DAY).to_string()),
        ..Begin::new(Retention::Forever)
    })
    .await;
    let by_the_bound = history.seed(State::Complete, Some(START - 22 * DAY)).await;
    let by_the_clock = history.seed(State::Complete, Some(START - 10 * DAY)).await;
    let young = history.seed(State::Complete, Some(START - DAY)).await;

    let counted = history.fixture.engine.count_expired("7d").await.expect("count");

    let pending = PendingExpiry {
        count: 2,
        remaining_seconds: 3_600,
    };
    assert_eq!(
        counted,
        CountExpiredResult {
            count: 1,
            pending: Some(pending)
        }
    );
    history.clock.advance(PAUSE);
    history.patch("7d").await;
    history.finished_pass(PAUSE).await;
    assert!(!history.is_listed(by_the_bound).await, "goes now");
    assert!(history.is_listed(by_the_clock).await);
    history.pass_after(EVERY).await;
    history.pass_after(EVERY).await;
    let last_held = history.clock.elapsed() + EVERY;
    history.clock.advance_to(last_held);
    history.waits(last_held, HOUR - last_held).await;
    history.clock.advance_to(HOUR);
    history.finished_pass(HOUR).await;
    assert!(!history.is_listed(by_the_clock).await, "goes once believed");
    assert!(history.is_listed(young).await);
}

/// Items go by the completion order, so a watched clock holds nothing.
#[tokio::test(start_paused = true)]
async fn items_count_what_the_pass_removes_while_a_clock_is_watched() {
    let history = History::begin(Begin {
        seen: None,
        ..Begin::new(Retention::Forever)
    })
    .await;
    let ids = [
        history.complete(3).await,
        history.complete(2).await,
        history.complete(1).await,
    ];

    let counted = history
        .fixture
        .engine
        .count_expired("2 items")
        .await
        .expect("count");

    assert_eq!(
        counted,
        CountExpiredResult {
            count: 1,
            pending: None
        }
    );
    history.clock.advance(PAUSE);
    history.patch("2 items").await;
    history.finished_pass(PAUSE).await;
    assert!(!history.is_listed(ids[0]).await);
    assert_eq!(history.listed().await, 2);
}
