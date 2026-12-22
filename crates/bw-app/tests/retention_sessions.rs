//! `history.retention` (FEATURES F-3.4) for a person who quits the app
//! between sessions: every start after a shutdown finds the wall clock
//! ahead of the time last trusted, and the engine goes on watching it
//! where the last run left it, so the policy still acts.

mod support;

use std::time::Duration;

use bw_core::job::State;
use bw_core::retention::Retention;
use support::history::{Begin, DAY, EVERY, History, START};

const MINUTE: Duration = Duration::from_secs(60);
const SESSION: Duration = Duration::from_secs(20 * 60);
const PENDING: &str = "history.pending";
/// 2000-01-01, as a machine whose clock battery is flat starts.
const FIRMWARE: i64 = 946_684_800;

fn last_ran_a_day_ago(policy: Retention) -> Begin {
    Begin {
        seen: Some((START - DAY).to_string()),
        ..Begin::new(policy)
    }
}

/// The pass 15 minutes into the session, then the rest of its 20 minutes.
async fn use_for_a_session(history: &History) {
    history.pass_after(EVERY).await;
    history.clock.advance(SESSION - EVERY);
}

/// The next day's session, on a clock that reads right.
async fn next_day(history: History) -> History {
    history
        .restart(Duration::from_secs(DAY as u64) - SESSION, 0)
        .await
}

#[tokio::test(start_paused = true)]
async fn twenty_minutes_a_day_removes_from_the_fourth_session_on() {
    let mut history = History::begin(last_ran_a_day_ago(Retention::Days(7))).await;
    // Due before the first session, between the fifth and sixth, and never:
    // each fourth session believes the reading watched since the last.
    let due_first = history.seed(State::Complete, Some(START - 7 * DAY - 7_200)).await;
    let due_fifth = history.seed(State::Complete, Some(START - 3 * DAY + 3_600)).await;
    let young = history.seed(State::Complete, Some(START + 2 * DAY)).await;

    for session in 1..=12 {
        if session > 1 {
            history = next_day(history).await;
        }
        use_for_a_session(&history).await;
        assert_eq!(
            history.is_listed(due_first).await,
            session < 4,
            "session {session}"
        );
        assert_eq!(
            history.is_listed(due_fifth).await,
            session < 12,
            "session {session}"
        );
        assert!(history.is_listed(young).await, "session {session}");
    }
}

/// The wall clock is ahead of the time last trusted at every start, so a
/// reading is watched for most of the time such a person uses the app.
#[tokio::test(start_paused = true)]
async fn a_download_after_a_shutdown_ages_from_the_watched_reading() {
    let history = History::begin(last_ran_a_day_ago(Retention::Days(7))).await;
    history.clock.advance(MINUTE);

    let downloaded = history.download().await;

    assert!(history.mark(PENDING).await.is_some(), "watched");
    assert_eq!(downloaded.ages_from, downloaded.completed_at);
}

#[tokio::test(start_paused = true)]
async fn a_clock_wrong_at_one_start_and_put_right_removes_nothing_and_is_forgotten() {
    let history = History::begin(last_ran_a_day_ago(Retention::Days(7))).await;
    let young = history.seed(State::Complete, Some(START - 5 * DAY)).await;
    use_for_a_session(&history).await;

    let history = history
        .restart(Duration::from_secs(DAY as u64) - SESSION, 400 * DAY)
        .await;
    history.clock.advance(5 * MINUTE);
    history.set_skew(0);
    history.pass_after(EVERY - 5 * MINUTE).await;

    assert!(history.is_listed(young).await);
    let now = history.now();
    assert_eq!(
        history.mark(PENDING).await,
        Some(format!("{now} {now} 0")),
        "the wrong reading and the time it was watched are gone"
    );
}

/// The clock reads 2000 at every start and is set right a few minutes
/// later: no reading is ever watched for an hour, and the history ages by
/// the time last trusted and the running time since.
#[tokio::test(start_paused = true)]
async fn a_clock_reset_at_every_start_is_never_believed_and_ages_by_the_lower_bound() {
    let mut history = History::begin(last_ran_a_day_ago(Retention::Days(7))).await;
    let by_the_bound = history.seed(State::Complete, Some(START - 8 * DAY + 1_200)).await;
    let due_by_real_time = history.seed(State::Complete, Some(START - 7 * DAY)).await;
    let young = history.seed(State::Complete, Some(START)).await;

    for session in 1..=6 {
        let off = Duration::from_secs(DAY as u64) - SESSION;
        let skew = FIRMWARE - history.now() - i64::try_from(off.as_secs()).expect("seconds");
        history = history.restart(off, skew).await;
        history.clock.advance(5 * MINUTE);
        history.set_skew(0);
        history.pass_after(EVERY - 5 * MINUTE).await;
        history.clock.advance(SESSION - EVERY);

        let ran = session * 15 * 60;
        let seen = history.seen().await.expect("seen");
        assert_eq!(seen, (START - DAY + ran).to_string(), "never believed");
        assert_eq!(
            history.is_listed(by_the_bound).await,
            session < 2,
            "session {session}"
        );
        assert!(history.is_listed(due_by_real_time).await, "session {session}");
        assert!(history.is_listed(young).await, "session {session}");
    }
}

/// Three sessions watched the clock for 45 minutes; the fourth starts on
/// a clock that reads 2000 and stays there.
#[tokio::test(start_paused = true)]
async fn a_start_behind_the_watched_reading_drops_it() {
    let mut history = History::begin(last_ran_a_day_ago(Retention::Days(7))).await;
    for _ in 1..=2 {
        use_for_a_session(&history).await;
        history = next_day(history).await;
    }
    use_for_a_session(&history).await;
    let off = Duration::from_secs(DAY as u64) - SESSION;
    let skew = FIRMWARE - history.now() - i64::try_from(off.as_secs()).expect("seconds");

    let history = history.restart(off, skew).await;
    use_for_a_session(&history).await;

    let seen = history.seen().await.expect("seen");
    assert_eq!(
        seen,
        (START - DAY + 4 * 900).to_string(),
        "2000 was never believed"
    );
    assert_eq!(history.mark(PENDING).await, None, "nor watched");
}

#[tokio::test(start_paused = true)]
async fn items_go_at_the_first_pass_after_a_restart() {
    // No time was ever trusted, and the start finds the clock watched.
    let history = History::begin(Begin {
        seen: None,
        ..Begin::new(Retention::Items(2))
    })
    .await;
    let ids = [
        history.complete(3).await,
        history.complete(2).await,
        history.complete(1).await,
    ];

    let history = next_day(history).await;

    assert!(!history.is_listed(ids[0]).await, "no clock holds items");
    assert!(history.is_listed(ids[1]).await);
    assert!(history.is_listed(ids[2]).await);
}

#[tokio::test(start_paused = true)]
async fn an_upgrade_with_no_trusted_time_watches_across_sessions() {
    let mut history = History::begin(Begin {
        seen: None,
        ..Begin::new(Retention::Days(7))
    })
    .await;
    assert_eq!(
        history.mark(PENDING).await,
        Some(format!("{START} {START} 0")),
        "the first reading is watched, and stored"
    );
    let old = history.complete(30).await;

    for session in 1..=4 {
        if session > 1 {
            history = next_day(history).await;
        }
        use_for_a_session(&history).await;
        assert_eq!(history.is_listed(old).await, session < 4, "session {session}");
    }
}
