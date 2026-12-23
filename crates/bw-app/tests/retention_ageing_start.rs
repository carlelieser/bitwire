//! `history.retention` (FEATURES F-3.4): a job that completes while the
//! engine trusts the time through a hold starts to age at once, never
//! before its own completion time.

mod support;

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
