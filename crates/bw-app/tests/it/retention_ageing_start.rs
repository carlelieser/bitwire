use crate::support;

use std::time::Duration;

use bw_core::retention::Retention;
use support::history::History;

const HOUR: Duration = Duration::from_secs(3_600);

/// 100 seconds ahead is within the slack, so the clock is in step and the
/// trusted time is the earlier.
#[tokio::test(start_paused = true)]
async fn a_download_never_ages_from_before_it_completed() {
    let history = History::start(Retention::Days(7), 100).await;
    history.passes_until(HOUR).await;
    history.set_skew(100);

    let downloaded = history.download().await;

    assert!(downloaded.retention.ages_from.is_some(), "ages at once");
    assert_eq!(downloaded.retention.ages_from, downloaded.status.completed_at);
}

/// The early download waits for the hold at two hours, so it goes two hours
/// late; the late one, after the first hold, ages at once.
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
