//! `history.retention` (FEATURES F-3.4) under a wall clock that is wrong:
//! the history ages by the time the engine trusts, which follows the wall
//! clock while it keeps pace with the time since boot.

use crate::support;

use std::sync::Arc;
use std::time::Duration;

use bw_core::job::State;
use bw_core::ports::{StatePort, StateWrite};
use bw_core::retention::Retention;
use support::Setup;
use support::history::{Begin, DAY, EVERY, History, START};

const HOUR: Duration = Duration::from_secs(3_600);
const MINUTE: Duration = Duration::from_secs(60);

/// Passes every 15 minutes until `until` after the clock's start.
#[tokio::test(start_paused = true)]
async fn time_asleep_counts_toward_age() {
    let history = History::start(Retention::Days(30), 100).await;
    let old = history.complete(29).await;

    history.clock.suspend(Duration::from_secs(2 * DAY as u64));
    history.pass_after(EVERY).await;

    assert!(!history.is_listed(old).await, "29 days and 2 asleep is past 30");
}

/// Awake 20 minutes a day, asleep the rest, with the engine running: each
/// day's pass ages the history by the day that passed.
#[tokio::test(start_paused = true)]
async fn twenty_minutes_a_day_keeps_up() {
    let history = History::start(Retention::Days(30), 100).await;
    let mut jobs = Vec::new();
    for day in 0..4 {
        // Turns 30 days old an hour before day `day + 1`'s pass.
        let completed = START - 30 * DAY + day * DAY - 3_600;
        jobs.push(history.seed(State::Complete, Some(completed)).await);
    }
    let awake = 20 * MINUTE;

    for day in 1..=4 {
        if day == 1 {
            history.pass_after(EVERY).await;
        } else {
            history.clock.suspend(Duration::from_secs(DAY as u64) - awake);
            history.pass_after(EVERY - (awake - EVERY)).await;
        }
        for (index, job) in jobs.iter().enumerate() {
            let is_kept = index >= day;
            assert_eq!(history.is_listed(*job).await, is_kept, "day {day}, job {index}");
        }
        history.clock.advance(awake - EVERY);
    }
}

#[tokio::test(start_paused = true)]
async fn a_brief_backwards_glitch_does_not_stop_the_history_ageing() {
    let history = History::start(Retention::Days(30), 100).await;
    let near = history.seed(State::Complete, Some(START - 30 * DAY + 600)).await;

    history.set_skew(-3 * DAY);
    history.pass_after(EVERY).await;
    assert!(history.is_listed(near).await, "a clock set back ages nothing");

    history.set_skew(0);
    history.pass_after(EVERY).await;
    assert!(
        !history.is_listed(near).await,
        "back on time, 30 days and 20 minutes"
    );
}

#[tokio::test(start_paused = true)]
async fn a_forward_jump_put_right_within_the_hour_removes_nothing() {
    let history = History::start(Retention::Days(30), 100).await;
    let young = history.complete(29).await;

    history.set_skew(400 * DAY);
    history.pass_after(EVERY).await;
    history.pass_after(EVERY).await;
    history.set_skew(0);
    history.passes_until(3 * HOUR).await;

    assert!(history.is_listed(young).await);
    let seen: i64 = history.seen().await.expect("seen").parse().expect("time");
    assert_eq!(seen, START + 3 * 3_600, "the jumped time was never trusted");
}

#[tokio::test(start_paused = true)]
async fn a_forward_jump_that_lasts_is_believed_after_an_hour() {
    let history = History::start(Retention::Days(30), 100).await;
    let young = history.complete(29).await;
    let later = history.complete(1).await;

    history.set_skew(2 * DAY);
    history.passes_until(EVERY + HOUR - EVERY).await;
    assert!(history.is_listed(young).await, "held for the hour");

    history.pass_after(EVERY).await;
    assert!(!history.is_listed(young).await, "believed, and applied in full");
    assert!(history.is_listed(later).await);
}

#[tokio::test(start_paused = true)]
async fn a_restart_holds_a_date_set_forward_while_off_for_an_hour() {
    let first = History::start(Retention::Days(30), 100).await;
    let young = first.complete(29).await;
    let setup = Setup {
        state: Arc::clone(&first.fixture.state),
        storage: Arc::clone(&first.fixture.storage),
        ..Setup::default()
    };
    drop(first.fixture);

    let second = History::begin(Begin {
        setup,
        skew: 365 * DAY,
        seen: None,
        ..Begin::new(Retention::Days(30))
    })
    .await;
    // The start resumes the watch the first start stored, whose hold
    // believes that start's reading plus the hour; the reading a year
    // ahead is then watched anew.
    second.passes_until(2 * HOUR - EVERY).await;
    assert!(
        second.is_listed(young).await,
        "a long shutdown is held like a jump"
    );

    second.pass_after(EVERY).await;
    assert!(!second.is_listed(young).await);
}

#[tokio::test(start_paused = true)]
async fn a_first_start_holds_for_an_hour() {
    let history = History::begin(Begin {
        seen: None,
        ..Begin::new(Retention::Days(30))
    })
    .await;
    let old = history.complete(40).await;

    history.passes_until(HOUR - EVERY).await;
    assert!(history.is_listed(old).await);

    history.pass_after(EVERY).await;
    assert!(!history.is_listed(old).await);
}

#[tokio::test(start_paused = true)]
async fn a_clock_wrong_only_at_boot_removes_nothing_by_it() {
    let history = History::begin(Begin {
        seen: None,
        skew: 365 * DAY,
        ..Begin::new(Retention::Days(30))
    })
    .await;
    let young = history.complete(29).await;
    let old = history.complete(40).await;

    // The step back, seen at the first pass, watches the corrected
    // reading anew: the running time watched before it does not count.
    history.set_skew(0);
    history.passes_until(HOUR).await;
    assert!(history.is_listed(old).await, "the corrected time is watched");

    history.pass_after(EVERY).await;
    assert!(!history.is_listed(old).await);
    assert!(history.is_listed(young).await);
}

#[tokio::test(start_paused = true)]
async fn an_unreadable_seen_time_is_reported_and_held() {
    let history = History::begin(Begin {
        seen: Some("yesterday".to_owned()),
        ..Begin::new(Retention::Days(30))
    })
    .await;
    let old = history.complete(40).await;

    history.pass_after(EVERY).await;

    assert!(history.is_listed(old).await, "not read as the wall clock");
    let warnings = history.warnings();
    assert!(
        warnings
            .iter()
            .any(|warning| warning.starts_with("history.seen does not hold a time")),
        "{warnings:?}"
    );
    history.passes_until(HOUR).await;
    assert!(!history.is_listed(old).await);
}

/// A watch 50 minutes in is stored, with a last reading that cannot be
/// read. Read as none, the floor would be the watch's expected time, and
/// the start, not behind it, would hold the watch ten minutes in. The start
/// is taken as behind the last reading instead: the watch is dropped, and
/// the clock is never believed in this run.
#[tokio::test(start_paused = true)]
async fn an_unreadable_last_reading_is_taken_as_a_start_behind_it() {
    let setup = Setup::default();
    let marks = [
        (
            "history.pending",
            format!("{} {} 3000 0", START - DAY, START - 600),
        ),
        ("history.read", "soon".to_owned()),
    ];
    let writes = marks.map(|(key, value)| StateWrite::PutSetting {
        key: key.to_owned(),
        value,
    });
    setup.state.commit(writes.to_vec()).await.expect("marks");
    let history = History::begin(Begin {
        setup,
        seen: Some((START - DAY).to_string()),
        ..Begin::new(Retention::Days(30))
    })
    .await;

    history.passes_until(2 * HOUR).await;

    let ran = i64::try_from((2 * HOUR).as_secs()).expect("seconds");
    let seen = (START - DAY + ran).to_string();
    assert_eq!(history.seen().await, Some(seen), "never believed");
    assert_eq!(history.mark("history.pending").await, None, "no watch stored");
    let warnings = history.warnings();
    assert!(
        warnings
            .iter()
            .any(|warning| warning.starts_with("history.read does not hold a time")),
        "{warnings:?}"
    );
}

/// A pass a change of policy runs mid-hold sets its next timer for the
/// moment the hold ends.
#[tokio::test(start_paused = true)]
async fn a_hold_wakes_the_pass_as_it_ends() {
    let history = History::start(Retention::Days(31), 100).await;
    let young = history.complete(29).await;
    history.set_skew(2 * DAY);
    history.passes_until(4 * EVERY).await;
    history.clock.advance(5 * MINUTE);
    let at = history.clock.elapsed();

    history.patch("30d").await;
    history.waits(at, 10 * MINUTE).await;
    assert!(
        history.is_listed(young).await,
        "held until an hour after 15 minutes"
    );

    history.pass_after(10 * MINUTE).await;
    assert!(!history.is_listed(young).await);
}
