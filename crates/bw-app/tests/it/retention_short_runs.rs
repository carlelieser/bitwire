use crate::support;

use std::time::Duration;

use bw_core::job::State;
use bw_core::retention::Retention;
use support::history::{Begin, DAY, EVERY, History, START};

const MINUTE: Duration = Duration::from_secs(60);
const PENDING: &str = "history.pending";
const HOLD: Duration = Duration::from_secs(3_600);

fn last_ran_a_day_ago(policy: Retention) -> Begin {
    Begin {
        seen: Some((START - DAY).to_string()),
        ..Begin::new(policy)
    }
}

/// The running time `history.pending` holds as watched, in seconds.
async fn watched(history: &History) -> u64 {
    let stored = history.mark(PENDING).await.expect("watched");
    let seconds = stored.split(' ').nth(2).expect("four numbers");
    seconds.parse().expect("seconds")
}

#[tokio::test(start_paused = true)]
async fn thirteen_minute_sessions_reach_the_hold_and_remove() {
    let session = 13 * MINUTE;
    let mut history = History::begin(last_ran_a_day_ago(Retention::Days(7))).await;
    let due = history.seed(State::Complete, Some(START - 7 * DAY)).await;
    for day in 1..=4 {
        if day > 1 {
            history = history
                .restart(Duration::from_secs(DAY as u64) - session, 0)
                .await;
        }
        history.clock.advance(session);
        assert!(history.is_listed(due).await, "day {day}");
    }
    let history = history
        .restart(Duration::from_secs(DAY as u64) - session, 0)
        .await;
    assert_eq!(
        watched(&history).await,
        4 * 13 * 60,
        "four stops took the time in"
    );

    history.pass_after(8 * MINUTE).await;

    assert!(!history.is_listed(due).await, "the hour was watched");
}

#[tokio::test(start_paused = true)]
async fn a_crash_loses_at_most_the_minute_since_the_last_mark() {
    let history = History::begin(Begin {
        mark: MINUTE,
        ..last_ran_a_day_ago(Retention::Days(7))
    })
    .await;
    for _ in 1..=14 {
        history.pass_after(MINUTE).await;
    }
    history.clock.advance(MINUTE / 2);

    let history = history
        .restart_after_crash(Duration::from_secs(DAY as u64), 0)
        .await;

    assert_eq!(
        watched(&history).await,
        14 * 60,
        "to the last mark, the half minute after it lost"
    );
}

#[tokio::test(start_paused = true)]
async fn twenty_minutes_a_day_removes_within_three_watches_of_the_due_time() {
    let mut history = History::begin(last_ran_a_day_ago(Retention::Days(7))).await;
    let due_first = history.seed(State::Complete, Some(START - 7 * DAY - 7_200)).await;
    // Due by the real time just as the ninth session's 15-minute pass, the
    // last before the hour is reached again, ages by its lower bound.
    let latest = history
        .seed(State::Complete, Some(START - 5 * DAY + 135 * 60))
        .await;
    let young = history.seed(State::Complete, Some(START + 5 * DAY)).await;
    let downloaded = history.download().await.id;

    for session in 1..=15 {
        if session > 1 {
            let off = Duration::from_secs(DAY as u64) - 20 * MINUTE;
            history = history.restart(off, 0).await;
        }
        history.pass_after(EVERY).await;
        assert_eq!(history.is_listed(latest).await, session < 10, "session {session}");
        history.clock.advance(5 * MINUTE);
        history.settled().await;
        assert_eq!(
            history.is_listed(due_first).await,
            session < 3,
            "session {session}"
        );
        assert_eq!(history.is_listed(latest).await, session < 9, "session {session}");
        assert_eq!(
            history.is_listed(downloaded).await,
            session < 15,
            "session {session}"
        );
        assert!(history.is_listed(young).await, "session {session}");
    }
}

async fn use_for(history: &History, length: Duration) {
    let remaining = HOLD - Duration::from_secs(watched(history).await);
    if remaining < length {
        history.pass_after(remaining).await;
        history.clock.advance(length - remaining);
    } else {
        history.clock.advance(length);
    }
    history.settled().await;
}

#[tokio::test(start_paused = true)]
async fn thirteen_minutes_a_day_ages_and_removes_a_download() {
    let session = 13 * MINUTE;
    let mut history = History::begin(last_ran_a_day_ago(Retention::Days(7))).await;
    let downloaded = history.download().await.id;

    for day in 1..=19 {
        if day > 1 {
            history = history
                .restart(Duration::from_secs(DAY as u64) - session, 0)
                .await;
        }
        use_for(&history, session).await;
        assert_eq!(history.is_listed(downloaded).await, day < 19, "day {day}");
    }
}
