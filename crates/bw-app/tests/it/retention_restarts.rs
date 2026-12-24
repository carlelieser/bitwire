//! `history.retention` (FEATURES F-3.4) when a reading watched across
//! restarts reaches the hold: the engine believes the reading it first
//! watched plus the running time watched since, never the wall clock of
//! the start that happened to finish the hold.

use crate::support;

use std::time::Duration;

use bw_core::job::State;
use bw_core::retention::Retention;
use support::history::{Begin, DAY, EVERY, History, START};

const YEAR: i64 = 365 * DAY;
const MINUTE: Duration = Duration::from_secs(60);
const HOUR: Duration = Duration::from_secs(3_600);
const HIGHEST: &str = "history.highest";

/// A session that ends with its pass, 15 minutes in.
async fn use_for_a_pass(history: &History) {
    history.pass_after(EVERY).await;
}

/// The next day's session, its wall clock `skew` seconds off.
async fn next_day(history: History, skew: i64) -> History {
    let off = Duration::from_secs(DAY as u64) - EVERY;
    history.restart(off, skew).await
}

async fn mark_time(history: &History, key: &str) -> i64 {
    let mark = history.mark(key).await.expect("stored");
    mark.parse().expect("a time")
}

/// Three days watch the right clock for 45 minutes in all; the fourth
/// day's start reads a year ahead and is not behind the reading watched,
/// so it goes on with it, and 15 minutes later the hold is reached.
#[tokio::test(start_paused = true)]
async fn a_start_a_year_ahead_does_not_inherit_the_time_watched_before_it() {
    let mut history = History::begin(Begin {
        seen: Some((START - DAY).to_string()),
        ..Begin::new(Retention::Days(7))
    })
    .await;
    let days_old = history.seed(State::Complete, Some(START - 2 * DAY)).await;
    let younger = history.seed(State::Complete, Some(START + DAY)).await;
    for day in 1..=3 {
        if day > 1 {
            history = next_day(history, 0).await;
        }
        use_for_a_pass(&history).await;
    }

    let history = next_day(history, YEAR).await;
    use_for_a_pass(&history).await;

    assert!(
        history.is_listed(days_old).await,
        "five days old by the real time"
    );
    assert!(history.is_listed(younger).await);
    let real = history.now();
    assert!(
        mark_time(&history, HIGHEST).await <= real,
        "never above the real time"
    );
    assert_eq!(
        mark_time(&history, "history.seen").await,
        START + 3_600,
        "the first reading and the hour watched since"
    );

    let history = next_day(history, 0).await;
    let downloaded = history.download().await;
    assert_eq!(downloaded.ages_from, None, "waits for the next hold");
    use_for_a_pass(&history).await;
    assert!(history.is_listed(days_old).await, "six days old");
}

/// A dual-boot machine whose hardware clock keeps local time: each start
/// reads two hours ahead until the clock is stepped back a minute in, in
/// sessions of 30 minutes. On the first day the watch is begun anew from
/// the step, 15 minutes in; on the next, the step comes before the run
/// added running time, so the watch goes on from the corrected reading
/// with the time watched before, and the hour is reached on the fourth.
#[tokio::test(start_paused = true)]
async fn a_clock_stepped_back_early_in_each_run_is_still_believed() {
    let mut history = History::begin(Begin {
        seen: Some((START - DAY).to_string()),
        skew: 2 * 3_600,
        ..Begin::new(Retention::Days(7))
    })
    .await;
    let due = history.seed(State::Complete, Some(START - 7 * DAY + 1_800)).await;
    let near = history.seed(State::Complete, Some(START - 4 * DAY + 3_600)).await;
    let young = history.seed(State::Complete, Some(START - 3 * DAY)).await;
    for day in 1..=4 {
        if day > 1 {
            let off = Duration::from_secs(DAY as u64) - 2 * EVERY;
            history = history.restart(off, 2 * 3_600).await;
        }
        history.clock.advance(MINUTE);
        history.set_skew(0);
        history.pass_after(EVERY - MINUTE).await;
        history.pass_after(EVERY).await;
        assert_eq!(history.is_listed(due).await, day < 4, "day {day}");
    }

    assert_eq!(
        mark_time(&history, "history.highest").await,
        START + 900 + 3_600,
        "the reading stepped to, and the hour watched since"
    );
    assert!(
        history.is_listed(near).await,
        "not by the reading two hours ahead"
    );
    assert!(history.is_listed(young).await);
}

/// As above, with the belief stored every minute: each run adds a minute
/// before the clock is stepped back, so each step begins the watch anew
/// and no 30-minute run holds it. The history ages by the lower bound,
/// which runs only with the engine, so a download due by the real time is
/// kept until a run keeps step for an hour after the step: late by the
/// days the engine was off, never early.
#[tokio::test(start_paused = true)]
async fn a_clock_stepped_back_after_the_first_minute_waits_for_an_hour_after_it() {
    let mut history = History::begin(Begin {
        seen: Some((START - DAY).to_string()),
        skew: 2 * 3_600,
        mark: MINUTE,
        ..Begin::new(Retention::Days(7))
    })
    .await;
    let due = history
        .seed(State::Complete, Some(START - 7 * DAY + 3 * DAY))
        .await;
    let young = history.seed(State::Complete, Some(START - 3 * DAY)).await;
    for day in 1..=4 {
        if day > 1 {
            let off = Duration::from_secs(DAY as u64) - 2 * EVERY;
            history = history.restart(off, 2 * 3_600).await;
        }
        history.pass_after(MINUTE).await;
        history.set_skew(0);
        history.pass_after(EVERY - MINUTE).await;
        history.pass_after(EVERY).await;
        assert!(
            history.is_listed(due).await,
            "day {day}: due a day ago, never held"
        );
    }
    history.passes_until(MINUTE + HOUR).await;
    assert!(history.is_listed(due).await, "an hour since the step is not up");
    history.passes_until(2 * MINUTE + HOUR + EVERY).await;
    assert!(!history.is_listed(due).await, "held an hour after the step");
    assert!(history.is_listed(young).await);
}
