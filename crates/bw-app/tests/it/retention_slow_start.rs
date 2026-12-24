//! `history.retention` (FEATURES F-3.4) after a start on a clock that
//! reads behind the real time but ahead of the time last trusted: a
//! download finished then never starts to age before it finished.

use crate::support;

use std::time::Duration;

use bw_core::ids::JobId;
use bw_core::ports::StatePort;
use bw_core::retention::Retention;
use bw_core::time::Timestamp;
use support::history::{Begin, DAY, EVERY, History, START};

const MINUTE: Duration = Duration::from_secs(60);
const HOUR: i64 = 3_600;

async fn ages_from(history: &History, id: JobId) -> Option<Timestamp> {
    let job = history.fixture.state.job(id).await.expect("read");
    job.expect("listed").ages_from
}

/// The engine last believed the time 30 days ago, and starts on a clock
/// 29 days slow; a download finishes 10 minutes in, the slow reading is
/// held at the hour, and the network sets the clock right 10 minutes later.
#[tokio::test(start_paused = true)]
async fn a_download_on_a_slow_clock_set_right_lives_to_its_due_time() {
    let history = History::begin(Begin {
        seen: Some((START - 30 * DAY).to_string()),
        skew: -29 * DAY,
        ..Begin::new(Retention::Days(7))
    })
    .await;
    history.clock.advance(10 * MINUTE);
    let downloaded = history.download().await.id;
    history.pass_after(5 * MINUTE).await;
    history.passes_until(4 * EVERY).await;
    assert_eq!(ages_from(&history, downloaded).await, None, "held, not aged");
    history.clock.advance(10 * MINUTE);
    history.set_skew(0);
    history.pass_after(5 * MINUTE).await;
    let corrected = history.now();
    history.passes_until(9 * EVERY).await;

    let started = ages_from(&history, downloaded).await;
    assert_eq!(started, Some(Timestamp(corrected + HOUR)), "the hold after");
    let due = START + 10 * 60 + 7 * DAY;
    // Asleep until the pass a minute before it is due by the real time.
    let asleep = due - 60 - (history.now() + 15 * 60);
    history.clock.suspend(Duration::from_secs(asleep as u64));
    history.pass_after(EVERY).await;
    assert_eq!(history.now(), due - 60);
    assert!(history.is_listed(downloaded).await, "kept to its due time");
    history.clock.suspend(Duration::from_secs(3 * HOUR as u64));
    history.pass_after(EVERY).await;
    assert!(!history.is_listed(downloaded).await, "gone once past it");
}

/// A 30-minute session on day 0, then a start on day 30 on a clock that
/// reads day 1, not behind the watch stored, which goes on. A download
/// finished then waits past that watch's hold, which believes day 0 plus
/// the hour, and the next, set right meanwhile, ages it from day 30.
#[tokio::test(start_paused = true)]
async fn a_download_late_in_a_resumed_watch_waits_for_a_later_hold() {
    let history = History::begin(Begin {
        seen: Some((START - DAY).to_string()),
        ..Begin::new(Retention::Days(7))
    })
    .await;
    history.pass_after(EVERY).await;
    history.pass_after(EVERY).await;
    let off = Duration::from_secs(30 * DAY as u64) - 2 * EVERY;
    let history = history.restart(off, -29 * DAY).await;
    history.clock.advance(5 * MINUTE);
    let finished = history.now();
    let downloaded = history.download().await.id;
    history.pass_after(10 * MINUTE).await;
    history.pass_after(EVERY).await;
    assert_eq!(ages_from(&history, downloaded).await, None, "held, not aged");

    history.clock.advance(10 * MINUTE);
    history.set_skew(0);
    history.pass_after(5 * MINUTE).await;
    let corrected = history.now();
    history.passes_until(7 * EVERY).await;

    let started = ages_from(&history, downloaded).await.expect("ageing");
    assert!(started.0 >= finished, "not before day 30");
    assert_eq!(started, Timestamp(corrected + HOUR));
}
