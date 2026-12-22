//! `history.retention` (FEATURES F-3.4) when a reading watched across
//! restarts reaches the hold: the engine believes the reading it first
//! watched plus the running time watched since, never the wall clock of
//! the start that happened to finish the hold.

mod support;

use std::time::Duration;

use bw_core::job::State;
use bw_core::retention::Retention;
use support::history::{Begin, DAY, EVERY, History, START};

const YEAR: i64 = 365 * DAY;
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
    assert_eq!(
        downloaded.ages_from, downloaded.completed_at,
        "ages from the right clock once it is back"
    );
    use_for_a_pass(&history).await;
    assert!(history.is_listed(days_old).await, "six days old");
}
