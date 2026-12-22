//! `history.retention` (FEATURES F-3.4) on a first start after the
//! upgrade, on a wall clock that is wrong for the hour the engine first
//! watches it: the history from before the upgrade starts to age at the
//! time first believed, or its own completion time where that is later.

mod support;

use std::time::Duration;

use bw_core::ports::StatePort;
use bw_core::retention::Retention;
use support::history::{Begin, DAY, EVERY, History, START};

const HOUR: Duration = Duration::from_secs(3_600);
/// 2000-01-01, as a machine whose clock battery is flat starts.
const FIRMWARE: i64 = 946_684_800;

fn first_start(skew: i64) -> Begin {
    Begin {
        seen: None,
        skew,
        ..Begin::new(Retention::Days(30))
    }
}

/// An hour offline on a flat battery's date is believed; the clock is
/// then set right and believed in turn an hour later.
#[tokio::test(start_paused = true)]
async fn a_past_date_believed_first_never_ages_old_history_from_it() {
    let history = History::begin(first_start(FIRMWARE - START)).await;
    let recent = history.seed_unaged(START - 2 * DAY).await;
    let old = history.seed_unaged(START - 40 * DAY).await;
    history.passes_until(HOUR).await;
    assert!(history.is_listed(old).await, "2000 is believed, and ages nothing");

    history.set_skew(0);
    history.passes_until(3 * HOUR).await;

    assert!(history.is_listed(recent).await, "two days old, not 26 years");
    assert!(!history.is_listed(old).await, "forty days old by its completion");
}

/// A first hour three days ahead is believed; set right, the clock reads
/// behind the highest time believed, so nothing goes and new downloads
/// start to age only once the real time has caught up with it.
#[tokio::test(start_paused = true)]
async fn a_future_date_believed_first_deletes_nothing_and_holds_new_ageing() {
    let ahead = 3 * DAY;
    let history = History::begin(first_start(ahead)).await;
    let old = history.seed_unaged(START - 40 * DAY).await;
    history.passes_until(HOUR).await;
    history.set_skew(0);
    history.passes_until(3 * HOUR).await;

    let downloaded = history.download().await;

    assert!(history.is_listed(old).await, "aged from the date ahead");
    assert_eq!(downloaded.ages_from, None, "held below the highest time");
    let highest: i64 = history
        .mark("history.highest")
        .await
        .expect("stored")
        .parse()
        .expect("time");
    history.clock.suspend(Duration::from_secs(ahead as u64));
    history.pass_after(EVERY).await;
    let stamped = history.fixture.state.job(downloaded.id).await.expect("read");
    let ages_from = stamped.expect("listed").ages_from.expect("ageing now");
    assert!(ages_from.0 >= highest, "never before the highest time believed");
    assert!(history.is_listed(old).await);
}
