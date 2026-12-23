//! FEATURES F-2.3: a request answered with `Retry-After` quiets its host
//! before its connection is released, so the request waiting in line for
//! that connection sends nothing to the host until the period is over.
//! The waiter is woken as the connection is released, before the job
//! whose request was answered runs again (Tokio runs woken tasks in the
//! order they woke), so a quiet period recorded only afterwards lets the
//! waiter send first; recorded before, no order lets it. The probe case
//! pins that the gateway quiets the host while the probe holds its
//! permit; the range case, that a connection does before it lets go of
//! its lane.

use std::time::Duration;

use bw_app::Settings;
use tokio::time::Instant;

use crate::support::hosted::{Hosted, capped};

const FIRST: &str = "https://example.com/first/file.bin";
const SECOND: &str = "https://example.com/second/file.bin";
const AFTER: Duration = Duration::from_secs(30);

#[tokio::test(start_paused = true)]
async fn a_busy_probe_quiets_its_host_before_the_next_in_line_sends() {
    let hosted = Hosted::start(capped(1, 64)).await;
    hosted.add(FIRST).await;
    let probe = hosted.held_of(FIRST).await;
    hosted.waiting(SECOND).await;

    let answered = Instant::now();
    hosted.server.busy(probe.id, AFTER);

    let next = hosted.held("the next request", |_| true).await;
    assert!(
        next.at >= answered + AFTER,
        "{next:?} came during the quiet period"
    );
    assert_eq!(hosted.server.breaches(), Vec::<String>::new());
}

#[tokio::test(start_paused = true)]
async fn a_busy_range_quiets_its_host_before_the_next_in_line_sends() {
    // One connection per job: the next in line is the other job's probe.
    let one = Settings {
        connections_per_job: 1,
        ..capped(1, 64)
    };
    let hosted = Hosted::start(one).await;
    let (_, range) = hosted.downloading(FIRST).await;
    hosted.waiting(SECOND).await;

    let answered = Instant::now();
    hosted.server.busy(range.id, AFTER);

    let next = hosted.held("the next request", |_| true).await;
    assert!(
        next.at >= answered + AFTER,
        "{next:?} came during the quiet period"
    );
    assert_eq!(hosted.server.breaches(), Vec::<String>::new());
}
