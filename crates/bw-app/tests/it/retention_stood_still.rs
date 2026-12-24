//! `history.retention` (FEATURES F-3.4) on a machine whose wall clock
//! stands still while it is off, as one that restores the time it last
//! saved at boot does: each start reads in step with the belief stored,
//! and is watched all the same.

use crate::support;

use std::time::Duration;

use bw_core::ids::JobId;
use bw_core::ports::StatePort;
use bw_core::retention::Retention;
use bw_core::time::Timestamp;
use support::history::{Begin, DAY, EVERY, History, START};

const MINUTE: Duration = Duration::from_secs(60);
const PENDING: &str = "history.pending";

async fn ages_from(history: &History, id: JobId) -> Option<Timestamp> {
    let job = history.fixture.state.job(id).await.expect("read");
    job.expect("listed").ages_from
}

/// Four 30-minute sessions a day apart, each starting where the last
/// stopped; a download finishes 10 minutes into the first. The watch the
/// first start begins holds in the second session, before the download;
/// the watch the third start begins holds in the fourth and ages it.
#[tokio::test(start_paused = true)]
async fn a_clock_that_stood_still_while_off_is_watched_at_every_start() {
    let mut history = History::begin(Begin::new(Retention::Days(7))).await;
    assert!(history.mark(PENDING).await.is_some(), "watched at the start");
    history.clock.advance(10 * MINUTE);
    let downloaded = history.download().await.id;
    history.pass_after(5 * MINUTE).await;
    history.pass_after(EVERY).await;
    for session in 2..=4 {
        let skew = -(session - 1) * DAY;
        history = history.restart(Duration::from_secs(DAY as u64), skew).await;
        assert!(history.mark(PENDING).await.is_some(), "session {session}");
        history.pass_after(EVERY).await;
        history.pass_after(EVERY).await;
        let expected = (session == 4).then_some(Timestamp(START + 7_200));
        assert_eq!(
            ages_from(&history, downloaded).await,
            expected,
            "session {session}"
        );
    }
}
