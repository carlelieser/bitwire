//! `history.retention` (FEATURES F-3.4): a job that completes while the
//! engine trusts the time through a hold starts to age at once, never
//! before its own completion time.

use crate::support;

use std::time::Duration;

use bw_core::retention::Retention;
use support::history::History;

const HOUR: Duration = Duration::from_secs(3_600);

/// Held at the hour, the wall clock then reads 100 seconds ahead of the
/// trusted time, within the slack, so it is in step and the trusted time
/// is the earlier.
#[tokio::test(start_paused = true)]
async fn a_download_never_ages_from_before_it_completed() {
    let history = History::start(Retention::Days(7), 100).await;
    history.passes_until(HOUR).await;
    history.set_skew(100);

    let downloaded = history.download().await;

    assert!(downloaded.ages_from.is_some(), "ages at once");
    assert_eq!(downloaded.ages_from, downloaded.completed_at);
}

/// A machine left running on a right clock: its first reading is watched
/// for an hour, and a download at the first pass, placed after that
/// reading, waits for the hold of the clock followed in step from that
/// hour, so it goes two hours after it was due; one after the first hold
/// ages at once and goes at the first pass after it is due, 15 minutes
/// later.
#[tokio::test(start_paused = true)]
async fn a_machine_left_running_removes_by_its_holds_and_the_next_pass() {
    let minute = Duration::from_secs(60);
    let day = Duration::from_secs(24 * 3_600);
    let history = History::start(Retention::Days(1), 100).await;
    history.pass_after(15 * minute).await;
    let early = history.download().await;
    history.passes_until(HOUR + 15 * minute).await;
    let late = history.download().await;

    history.passes_until(day + HOUR + 15 * minute).await;
    assert!(history.is_listed(late.id).await, "due as this pass began");
    history.pass_after(15 * minute).await;
    assert!(!history.is_listed(late.id).await, "at the next pass");
    history.passes_until(day + 2 * HOUR).await;
    assert!(
        history.is_listed(early.id).await,
        "aged from the hold at two hours"
    );
    history.pass_after(15 * minute).await;
    assert!(!history.is_listed(early.id).await, "two hours after it was due");
}
