//! `history.countExpired` (FEATURES F-3.4): what a new `history.retention`
//! would remove, counted without removing, for the confirmation that asks
//! before the setting changes.

use crate::support;

use std::time::Duration;

use bw_app::AppError;
use bw_core::api::history::{CountExpiredResult, PendingExpiry};
use bw_core::ids::JobId;
use bw_core::job::State;
use bw_core::ports::StatePort;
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

/// The count writes the ageing start the hold [`owing`] reaches owes
/// first, as the pass does, so the history from before the upgrade counts
/// among what goes once the clock is believed.
#[tokio::test(start_paused = true)]
async fn the_count_writes_what_a_hold_owes_before_counting() {
    let (history, old) = owing().await;

    let counted = history.fixture.engine.count_expired("1d").await.expect("count");

    let pending = counted.pending.expect("a reading is watched");
    assert_eq!((counted.count, pending.count), (0, 1), "{counted:?}");
    assert!(history.is_listed(old).await, "the count removes none");
}

/// What the hold owes is written by the first count: a second finds
/// nothing owed, writes only the reading it took, and counts the same.
#[tokio::test(start_paused = true)]
async fn a_second_count_writes_nothing_and_counts_the_same() {
    let (history, old) = owing().await;
    let engine = &history.fixture.engine;
    let ages_from = async || {
        history
            .fixture
            .state
            .job(old)
            .await
            .expect("read")
            .expect("listed")
            .ages_from
    };
    let first = engine.count_expired("1d").await.expect("count");
    let written = *history.fixture.state.commits().borrow();
    let aged = ages_from().await;

    let second = engine.count_expired("1d").await.expect("count");

    assert!(aged.is_some(), "the first count wrote the ageing start");
    assert_eq!(second, first);
    assert_eq!(ages_from().await, aged);
    assert_eq!(
        *history.fixture.state.commits().borrow(),
        written + 1,
        "the second count wrote more than its reading"
    );
}

/// A watch resumed after a day and an hour off has ten minutes left, and
/// its pass is due then. Five minutes in, the machine sleeps for ten: the
/// mark a minute after it wakes reaches the hour, held believing a time
/// behind the clock, which is then watched anew, and a mark that leaves a
/// reading watched runs no pass, so the ageing start the hold owes the
/// history from before the upgrade is not yet written. Says that history.
async fn owing() -> (History, JobId) {
    let minute = Duration::from_secs(60);
    let history = History::begin(Begin {
        mark: minute,
        unaged: vec![START - 10 * DAY],
        ..Begin::new(Retention::Forever)
    })
    .await;
    let old = history.unaged[0];
    history.pass_after(50 * minute).await;
    let history = history.restart(Duration::from_secs(DAY as u64) + HOUR, 0).await;
    history.pass_after(5 * minute).await;
    history.clock.suspend(10 * minute);
    history.pass_after(minute).await;
    (history, old)
}

/// A count that reaches a hold the engine has not, the machine asleep
/// past the hour of a first start's watch, writes the ageing start that
/// hold owes; a second count reaches it again and changes nothing.
#[tokio::test(start_paused = true)]
async fn a_count_that_reaches_a_hold_itself_changes_nothing_when_repeated() {
    let minute = Duration::from_secs(60);
    let history = History::begin(Begin {
        mark: minute,
        seen: None,
        unaged: vec![START - 10 * DAY],
        ..Begin::new(Retention::Forever)
    })
    .await;
    let old = history.unaged[0];
    history.pass_after(50 * minute).await;
    history.clock.suspend(15 * minute);
    let engine = &history.fixture.engine;
    let ages_from = async || {
        history
            .fixture
            .state
            .job(old)
            .await
            .expect("read")
            .expect("listed")
            .ages_from
    };
    let first = engine.count_expired("1d").await.expect("count");
    let aged = ages_from().await;

    let second = engine.count_expired("1d").await.expect("count");

    assert!(aged.is_some(), "the first count wrote the ageing start");
    assert_eq!(second, first);
    assert_eq!(ages_from().await, aged);
}
