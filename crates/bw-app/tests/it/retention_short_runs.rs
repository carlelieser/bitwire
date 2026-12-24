//! `history.retention` (FEATURES F-3.4) for engines that run for less
//! than a pass interval at a time: a stop takes in the wall clock, so a
//! run's running time counts to its end, and while a reading is watched
//! the engine stores it every minute, so a crash loses at most a minute.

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

/// A CLI download of 3 minutes and the 10 minutes idle exit waits: no
/// pass falls due after the one at start, so only the stops count the
/// time, 13 minutes a session, and the fifth session reaches the hour.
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

/// 20 minutes a day, with passes at start and 15 minutes in: each stop
/// takes in the time to the session's end, so every third session reaches
/// an hour watched at the pass the hold's end wakes, 20 minutes in, which
/// believes the reading of three days before plus that hour. The lower
/// bound so lags the real time by three to six days, and a job already
/// ageing goes up to 6 days less 115 minutes after it was due by the real
/// time. A download waits for the hold of the watch after the one it
/// finished in, which ages it from the first hold's time plus an hour: one
/// finished as the first session starts goes at the fifth hold, in the
/// fifteenth session, 7 days and 20 minutes after it was due.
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

/// Runs a session of `length`, the pass the hold's end wakes included.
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

/// 13 minutes a day: the holds come in the 5th session 8 minutes in, the
/// 10th (3), the 14th (11), and the 19th (6). A download finished as the
/// first session starts ages from the second hold's belief, the first
/// hold's reading plus an hour, and goes at the fourth hold, 11 days and
/// 6 minutes after it was due.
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
