//! `history.retention` (FEATURES F-3.4) for a person who quits the app
//! between sessions: every start after a shutdown finds the wall clock
//! ahead of the time last trusted, and the engine goes on watching it
//! where the last run left it, so the policy still acts.

use crate::support;

use std::time::Duration;

use bw_core::job::State;
use bw_core::ports::StatePort;
use bw_core::retention::Retention;
use bw_core::time::Timestamp;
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

/// The pass 15 minutes into the session, then the rest of its 20 minutes
/// and any pass due by then.
async fn use_for_a_session(history: &History) {
    history.pass_after(EVERY).await;
    history.clock.advance(SESSION - EVERY);
    history.settled().await;
}

/// The next day's session, on a clock that reads right.
async fn next_day(history: History) -> History {
    history
        .restart(Duration::from_secs(DAY as u64) - SESSION, 0)
        .await
}

/// The wall clock is ahead of the time last trusted at every start, so a
/// reading is watched for most of the time such a person uses the app: a
/// download finished during a watch waits for the hold of the watch after,
/// which first read the clock once the first was held.
#[tokio::test(start_paused = true)]
async fn a_download_during_a_watch_ages_from_the_hold_after_it() {
    let mut history = History::begin(last_ran_a_day_ago(Retention::Days(7))).await;
    history.clock.advance(MINUTE);
    let downloaded = history.download().await.id;
    assert!(history.mark(PENDING).await.is_some(), "watched");
    let ages_from = async |history: &History| {
        let job = history.fixture.state.job(downloaded).await.expect("read");
        job.expect("listed").ages_from
    };

    let mut second_watch_first = 0;
    for session in 1..=6 {
        if session > 1 {
            history = next_day(history).await;
        }
        if session == 3 {
            // The first watch is held 20 minutes in, and the next begins.
            second_watch_first = history.now() + 20 * 60;
        }
        use_for_a_session(&history).await;
        let expected = (session == 6).then(|| Timestamp(second_watch_first + 3_600));
        assert_eq!(ages_from(&history).await, expected, "session {session}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_clock_wrong_at_one_start_and_put_right_removes_nothing_and_is_not_watched() {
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
        Some(format!("{START} {now} 1200 0")),
        "the wrong reading is gone, the 20 minutes watched before it stay"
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

        // Each stop took in the time to its session's end.
        let ran = (session - 1) * 20 * 60 + 15 * 60;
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

/// Three sessions of 15 minutes watched the clock for 45 minutes; the
/// fourth starts on a clock that reads 2000 and stays there. That start
/// reads behind the watch, so it is watched from nothing, earns no running
/// time while the clock keeps step with it, and is not stored: the next
/// start is checked against the last reading instead.
#[tokio::test(start_paused = true)]
async fn a_start_behind_the_watched_reading_drops_it() {
    let mut history = History::begin(last_ran_a_day_ago(Retention::Days(7))).await;
    let off = Duration::from_secs(DAY as u64) - EVERY;
    for _ in 1..=2 {
        history.pass_after(EVERY).await;
        history = history.restart(off, 0).await;
    }
    history.pass_after(EVERY).await;
    let skew = FIRMWARE - history.now() - i64::try_from(off.as_secs()).expect("seconds");

    let history = history.restart(off, skew).await;
    history.pass_after(EVERY).await;

    let seen = history.seen().await.expect("seen");
    assert_eq!(
        seen,
        (START - DAY + 4 * 900).to_string(),
        "2000 was never believed"
    );
    assert_eq!(history.mark(PENDING).await, None, "no watch stored");
    let read = (FIRMWARE + 900).to_string();
    assert_eq!(history.mark("history.read").await, Some(read), "the last reading");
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
        Some(format!("{START} {START} 0 0")),
        "the first reading is watched, and stored"
    );
    let old = history.complete(30).await;

    // An hour is watched at the end of the third session.
    for session in 1..=3 {
        if session > 1 {
            history = next_day(history).await;
        }
        use_for_a_session(&history).await;
        assert_eq!(history.is_listed(old).await, session < 3, "session {session}");
    }
}
