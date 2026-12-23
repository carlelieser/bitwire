//! `history.retention` (FEATURES F-3.4) goes by the order jobs completed
//! in and by the trusted time, never by what the wall clock read as a job
//! completed: a day of a fast clock or a clock that read 1970 removes no
//! download that should stay.

use crate::support;

use std::time::Duration;

use bw_core::ids::JobId;
use bw_core::ports::{StatePort, StateWrite};
use bw_core::retention::Retention;
use support::history::{Begin, DAY, EVERY, History, START};

const HOUR: Duration = Duration::from_secs(3_600);

/// Sets the wall clock a day fast and passes until the engine believes it.
async fn run_a_day_fast(history: &History) {
    history.set_skew(DAY);
    let held_from = history.clock.elapsed() + EVERY;
    history.passes_until(held_from + HOUR).await;
}

#[tokio::test(start_paused = true)]
async fn items_keep_a_download_finished_after_a_fast_day() {
    let history = History::start(Retention::Items(3), 100).await;
    run_a_day_fast(&history).await;
    let fast = [
        history.download().await,
        history.download().await,
        history.download().await,
    ];
    history.set_skew(0);
    history.pass_after(EVERY).await;

    let new = history.download().await;
    history.pass_after(EVERY).await;

    assert!(
        history.is_listed(new.id).await,
        "completed last, so among the newest"
    );
    assert!(!history.is_listed(fast[0].id).await, "completed first");
    assert!(history.is_listed(fast[2].id).await);
}

#[tokio::test(start_paused = true)]
async fn items_keep_a_download_finished_while_the_clock_read_1970() {
    let history = History::start(Retention::Items(2), 100).await;
    let first = history.download().await;
    let second = history.download().await;
    history.set_skew(-START);
    history.pass_after(EVERY).await;

    let in_1970 = history.download().await;
    history.pass_after(EVERY).await;

    assert!(
        in_1970.completed_at.expect("completed").0 < DAY,
        "shown as the clock read"
    );
    assert!(history.is_listed(in_1970.id).await, "completed last");
    assert!(history.is_listed(second.id).await);
    assert!(!history.is_listed(first.id).await);
}

#[tokio::test(start_paused = true)]
async fn days_keep_a_download_finished_while_the_clock_read_1970() {
    let history = History::start(Retention::Days(1), 100).await;
    history.set_skew(-START);
    history.pass_after(EVERY).await;
    let in_1970 = history.download().await;

    history.set_skew(0);
    history.pass_after(EVERY).await;

    assert!(
        history.is_listed(in_1970.id).await,
        "it ages from the hold an hour after the first pass in step"
    );
    let aged_at = history.clock.elapsed() + HOUR;
    let day = Duration::from_secs(DAY as u64);
    history.passes_until(aged_at + day).await;
    assert!(history.is_listed(in_1970.id).await, "a day since that pass");
    history.pass_after(EVERY).await;
    assert!(!history.is_listed(in_1970.id).await, "past it");
}

#[tokio::test(start_paused = true)]
/// The clock was put back a day once it had been believed fast: the
/// downloads that complete after wait for a hold not behind the fast
/// time, an hour after the real time passes it, so they live a day and up
/// to an hour longer, never shorter.
async fn days_age_the_downloads_of_a_fast_day_from_then() {
    let history = History::start(Retention::Days(1), 100).await;
    run_a_day_fast(&history).await;
    let fast = history.download().await;
    history.set_skew(0);
    history.passes_until(history.clock.elapsed() + HOUR + EVERY).await;

    let new = history.download().await;
    let completed = history.clock.elapsed();
    let day = Duration::from_secs(DAY as u64);
    history.passes_until(completed + day + EVERY).await;

    assert!(
        history.is_listed(new.id).await,
        "a day past it, held back by the day it was put back"
    );
    assert!(
        history.is_listed(fast.id).await,
        "aged from the fast time it was trusted at"
    );
    history.passes_until(completed + 2 * day + EVERY).await;
    assert!(
        history.is_listed(new.id).await,
        "aged from the hold after the fast time"
    );
    history.passes_until(completed + 2 * day + HOUR + EVERY).await;
    assert!(
        !history.is_listed(new.id).await,
        "two days and an hour after it completed"
    );
    assert!(!history.is_listed(fast.id).await);
}

#[tokio::test(start_paused = true)]
async fn a_clock_put_right_after_running_fast_is_watched_again() {
    let history = History::start(Retention::Days(30), 100).await;
    run_a_day_fast(&history).await;
    history.set_skew(0);
    history.passes_until(history.clock.elapsed() + HOUR + EVERY).await;
    let near = history.complete(29).await;

    // Behind the fast time once trusted, but ahead of the corrected one.
    history.set_skew(DAY - 2 * 3_600);
    history.pass_after(EVERY).await;

    assert!(
        history.is_listed(near).await,
        "a jump ahead of the corrected clock is held"
    );
    history.passes_until(history.clock.elapsed() + HOUR).await;
    assert!(!history.is_listed(near).await, "believed after the hour");
}

#[tokio::test(start_paused = true)]
async fn a_download_finished_while_the_clock_is_held_ages_from_the_hold_after() {
    let history = History::begin(Begin {
        seen: None,
        ..Begin::new(Retention::Days(1))
    })
    .await;
    let held = history.download().await;
    history.passes_until(HOUR).await;
    // The hold an hour after the one that believes the clock, which began
    // before the download completed.
    let aged_at = history.clock.elapsed() + HOUR;

    let day = Duration::from_secs(DAY as u64);
    history.passes_until(day + EVERY).await;
    assert!(
        history.is_listed(held.id).await,
        "a day since it completed, not since it aged"
    );
    history.passes_until(aged_at + day).await;
    assert!(history.is_listed(held.id).await, "a day since it aged");
    history.pass_after(EVERY).await;
    assert!(!history.is_listed(held.id).await, "past it");
}

/// A clock held a day ahead is never believed, and the download finished
/// meanwhile ages from the first time trusted after, or from its own
/// completion time where that is later: kept longer, never shorter.
#[tokio::test(start_paused = true)]
async fn a_download_finished_on_a_clock_held_ahead_ages_from_its_completion_time() {
    let history = History::start(Retention::Days(1), 100).await;
    history.set_skew(DAY);
    history.pass_after(EVERY).await;
    let ahead = history.download().await;
    history.set_skew(0);
    history.pass_after(EVERY).await;

    let day = Duration::from_secs(DAY as u64);
    history.passes_until(history.clock.elapsed() + day + EVERY).await;
    assert!(
        history.is_listed(ahead.id).await,
        "a day past the time trusted, not past its completion time"
    );
    history.passes_until(EVERY + 2 * day + EVERY).await;
    assert!(
        !history.is_listed(ahead.id).await,
        "a day past its completion time"
    );
}

/// 2020-01-01, as a laptop whose clock battery is flat starts offline.
const DEAD_BATTERY: i64 = 1_577_836_800;

/// Finishes a download, then starts ten hours later on a clock that reads
/// 2020, runs two hours offline, long enough for that clock to be
/// believed, finishes two downloads, and goes online: the clock is set
/// right and believed an hour later.
async fn a_dead_battery_day(policy: Retention) -> (History, JobId, [JobId; 2]) {
    let history = History::start(policy, 100).await;
    let before = history.download().await.id;
    let off = Duration::from_secs(10 * 3_600);
    let skew = DEAD_BATTERY - history.now() - i64::try_from(off.as_secs()).expect("seconds");
    let history = history.restart(off, skew).await;
    history.passes_until(HOUR).await;
    let offline = [history.download().await.id, history.download().await.id];
    history.passes_until(2 * HOUR).await;
    history.set_skew(0);
    history.passes_until(2 * HOUR + EVERY + HOUR).await;
    (history, before, offline)
}

#[tokio::test(start_paused = true)]
async fn days_keep_the_downloads_of_a_dead_battery_once_the_clock_is_right() {
    let (history, _, offline) = a_dead_battery_day(Retention::Days(30)).await;

    history.pass_after(EVERY).await;

    for id in offline {
        assert!(history.is_listed(id).await, "hours old, not years");
    }
}

#[tokio::test(start_paused = true)]
async fn items_keep_the_downloads_of_a_dead_battery_as_the_newest() {
    let (history, before, offline) = a_dead_battery_day(Retention::Items(2)).await;

    history.pass_after(EVERY).await;

    assert!(!history.is_listed(before).await, "completed before them");
    for id in offline {
        assert!(history.is_listed(id).await, "completed last");
    }
}

#[tokio::test(start_paused = true)]
async fn only_a_job_that_completes_takes_a_place_in_the_order() {
    let history = History::start(Retention::Forever, 100).await;

    let first = history.download().await;
    let second = history.download().await;

    assert_eq!(
        second.completion,
        first.completion.map(|place| place + 1),
        "the steps before completing take none"
    );
}

#[tokio::test(start_paused = true)]
async fn a_completion_count_the_store_cannot_read_goes_on_after_the_highest_job() {
    let history = History::start(Retention::Items(2), 100).await;
    let old = [history.complete(3).await, history.complete(2).await];
    let corrupt = StateWrite::PutSetting {
        key: "history.completions".to_owned(),
        value: "12 jobs".to_owned(),
    };
    history
        .fixture
        .state
        .commit(vec![corrupt])
        .await
        .expect("corrupt");

    let new = [history.download().await, history.download().await];
    history.pass_after(EVERY).await;

    assert!(!history.is_listed(old[0]).await, "completed before the new ones");
    assert!(!history.is_listed(old[1]).await);
    assert!(history.is_listed(new[0].id).await);
    assert!(history.is_listed(new[1].id).await);
    let warnings = history.warnings();
    let is_about_the_count = |line: &&String| line.contains("history.completions");
    assert_eq!(
        warnings.iter().filter(is_about_the_count).count(),
        1,
        "{warnings:?}"
    );
}
