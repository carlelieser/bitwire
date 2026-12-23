//! `history.retention` (FEATURES F-3.4) when `history.highest` cannot be
//! read at a start: it is rebuilt from the latest of `history.seen`, the
//! time `history.ageing` holds, and the latest time a complete job ages
//! from, written back, and reported once in the engine's log, so a clock
//! behind that was believed never becomes the floor.

use crate::support;

use std::time::Duration;

use bw_core::ports::{StatePort, StateWrite};
use bw_core::retention::Retention;
use support::Setup;
use support::history::{Begin, DAY, EVERY, History, START};

const HOUR: Duration = Duration::from_secs(3_600);
const HIGHEST: &str = "history.highest";

async fn lose_the_highest(state: &dyn StatePort) {
    let lost = StateWrite::PutSetting {
        key: HIGHEST.to_owned(),
        value: "lost".to_owned(),
    };
    state.commit(vec![lost]).await.expect("lost");
}

/// The warnings that say `history.highest` was rebuilt.
fn rebuilt(warnings: &[String]) -> Vec<&String> {
    let is_rebuilt = |warning: &&String| warning.starts_with("history.highest holds \"lost\"");
    warnings.iter().filter(is_rebuilt).collect()
}

/// The `BehindThenRight` path with the mark lost: a download ages on a
/// right clock, the clock is set three days back and believed an hour
/// later, and the engine stops. Rebuilt from that download's ageing start,
/// the floor is above the clock behind, so its hold in the next run lets
/// no download age by it, and once the clock is set right a download made
/// on it is not three days old.
#[tokio::test(start_paused = true)]
async fn a_lost_highest_never_lets_a_clock_behind_make_its_downloads_look_old() {
    let history = History::start(Retention::Days(1), 100).await;
    history.passes_until(2 * HOUR).await;
    let right = history.download().await;
    let ages_from = right.ages_from.expect("ages on the held clock");
    history.set_skew(-3 * DAY);
    history.passes_until(4 * HOUR).await;
    history.fixture.engine.stop().await;
    lose_the_highest(history.fixture.state.as_ref()).await;

    let history = history.restart_after_crash(EVERY, -3 * DAY).await;

    let mark = history.mark(HIGHEST).await;
    let reports = rebuilt(&history.warnings()).len();
    history.passes_until(2 * HOUR).await;
    let behind = history.download().await;
    assert_eq!(behind.ages_from, None, "behind the highest time believed");
    history.set_skew(0);
    history.passes_until(4 * HOUR).await;
    assert!(
        history.is_listed(behind.id).await,
        "hours old by the real time, not days"
    );
    assert_eq!(mark, Some(ages_from.0.to_string()), "the latest ageing start");
    assert_eq!(reports, 1, "reported once");
}

/// With no job ageing and no ageing start owed, the floor is
/// `history.seen`; it is written at the start and reported once however
/// many passes follow.
#[tokio::test(start_paused = true)]
async fn a_lost_highest_with_nothing_aged_rebuilds_to_the_seen_time() {
    let setup = Setup::default();
    lose_the_highest(setup.state.as_ref()).await;

    let history = History::begin(Begin {
        setup,
        ..Begin::new(Retention::Days(30))
    })
    .await;

    assert_eq!(history.mark(HIGHEST).await, Some(START.to_string()));
    history.passes_until(2 * HOUR).await;
    let warnings = history.warnings();
    let lines = rebuilt(&warnings);
    assert_eq!(lines.len(), 1, "{warnings:?}");
    let source = format!("rebuilt as {START}, the latest of history.seen ({START})");
    assert!(lines[0].contains(&source), "{}", lines[0]);
}
