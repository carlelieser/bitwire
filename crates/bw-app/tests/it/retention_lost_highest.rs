//! `history.retention` (FEATURES F-3.4) when `history.highest` cannot be
//! read at a start: it is rebuilt from the latest of `history.seen`, the
//! time `history.ageing` holds, and the latest believed time a complete
//! job started to age at, written back, and reported once in the engine's
//! log, so a clock behind that was believed never becomes the floor, nor a
//! clock ahead that never was.

use crate::support;

use std::sync::Arc;
use std::time::Duration;

use bw_app::Settings;
use bw_core::ports::{StatePort, StateWrite};
use bw_core::retention::Retention;
use bw_core::time::Timestamp;
use bw_testkit::fakes::{ManualClock, MemoryState};
use support::gated_state::GatedState;
use support::history::{Begin, DAY, EVERY, History, START};
use support::{Fixture, GatedProtocol, Setup, settings, within};

const HOUR: Duration = Duration::from_secs(3_600);
const HIGHEST: &str = "history.highest";
const SEEN: &str = "history.seen";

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

/// A download completes on a clock three days ahead, never believed, and
/// ages from that completion time under the lower time a hold believes;
/// the clock is then followed a day back and believed, and the mark lost.
/// Rebuilt from the time the hold believed, not the completion time ahead,
/// the floor lets a download on the right clock age at once.
#[tokio::test(start_paused = true)]
async fn a_lost_highest_is_rebuilt_from_believed_ageing_not_a_clock_ahead() {
    let history = History::start(Retention::Days(1), 100).await;
    history.passes_until(2 * HOUR).await;
    history.set_skew(3 * DAY);
    let ahead = history.download().await;
    history.set_skew(0);
    history.passes_until(4 * HOUR + EVERY).await;
    let aged = history
        .fixture
        .state
        .job(ahead.id)
        .await
        .expect("read")
        .expect("kept");
    let believed = aged.ageing_at.expect("aged by a hold");
    history.set_skew(-DAY);
    history.passes_until(7 * HOUR).await;
    history.fixture.engine.stop().await;
    lose_the_highest(history.fixture.state.as_ref()).await;

    let history = history.restart_after_crash(EVERY, 0).await;

    let mark = history.mark(HIGHEST).await;
    history.passes_until(2 * HOUR).await;
    let later = history.download().await;
    assert_eq!(
        aged.ages_from, ahead.completed_at,
        "ages from its completion ahead"
    );
    assert!(believed < aged.ages_from.expect("ages"), "{believed:?} {aged:?}");
    assert_eq!(mark, Some(believed.0.to_string()), "the believed ageing start");
    assert!(later.ages_from.is_some(), "on the right clock, ages at once");
}

/// The rebuilt mark is written before the start's first pass writes the
/// belief: with that write refused, the store already holds it.
#[tokio::test(start_paused = true)]
async fn a_lost_highest_is_written_back_before_the_first_pass_writes() {
    let state = Arc::new(MemoryState::default());
    let gated = Arc::new(GatedState::new(state.clone()));
    lose_the_highest(state.as_ref()).await;
    let history = History::launch(Begin {
        setup: Setup {
            state,
            ..Setup::default()
        },
        port: Some(gated.clone()),
        ..Begin::new(Retention::Days(30))
    })
    .await;
    gated.refuse_batches_with(|write| matches!(write, StateWrite::PutSetting { key, .. } if key == SEEN));

    history.finished_pass(Duration::ZERO).await;

    assert_eq!(history.mark(HIGHEST).await, Some(START.to_string()));
}

/// A load whose write back fails reports nothing; the next, which
/// succeeds, reports each unreadable mark once.
#[tokio::test(start_paused = true)]
async fn a_failed_rebuild_reports_the_other_marks_once() {
    let state = Arc::new(MemoryState::default());
    let gated = Arc::new(GatedState::new(state.clone()));
    lose_the_highest(state.as_ref()).await;
    let history = History::launch(Begin {
        setup: Setup {
            state,
            ..Setup::default()
        },
        port: Some(gated.clone()),
        seen: Some("x".to_owned()),
        ..Begin::new(Retention::Days(30))
    })
    .await;
    gated.refuse_batches_with(|write| match write {
        StateWrite::PutSetting { key, .. } | StateWrite::DeleteSetting(key) => key == HIGHEST,
        _ => false,
    });
    history.finished_pass(Duration::ZERO).await;
    gated.refuse_batches_with(|_| false);

    history.pass_after(EVERY).await;

    let warnings = history.warnings();
    let seen = warnings
        .iter()
        .filter(|line| line.starts_with("history.seen holds \"x\""));
    assert_eq!(seen.count(), 1, "{warnings:?}");
    assert_eq!(rebuilt(&warnings).len(), 1, "{warnings:?}");
}

/// Stored text the log quotes is cut to its first 64 bytes, back to the
/// start of a character that 64 bytes would split, and escaped.
#[tokio::test(start_paused = true)]
async fn the_log_quotes_a_marks_first_64_bytes_escaped() {
    let text = format!("\n{}é and more", "a".repeat(62));
    let setup = Setup::default();
    let damaged = ["history.highest", "history.completions"].map(|key| StateWrite::PutSetting {
        key: key.to_owned(),
        value: text.clone(),
    });
    setup
        .state
        .commit(damaged.into_iter().collect())
        .await
        .expect("damaged");

    let history = History::begin(Begin {
        setup,
        seen: Some(text.clone()),
        ..Begin::new(Retention::Days(30))
    })
    .await;

    let quoted = format!("\"\\n{}\"", "a".repeat(62));
    let warnings = history.warnings();
    for (key, what) in [
        (SEEN, "a time"),
        (HIGHEST, "a time"),
        ("history.completions", "a count"),
    ] {
        let line = format!("{key} holds {quoted}, which is not {what}");
        assert!(
            warnings.iter().any(|warning| warning.starts_with(&line)),
            "{line} in {warnings:?}"
        );
    }
}

/// The rebuild runs at the first pass, before anyone asks for the
/// engine's warnings: the first to ask still reads its line.
#[tokio::test(start_paused = true)]
async fn the_rebuild_line_reaches_the_first_to_ask_for_warnings() {
    let clock = Arc::new(ManualClock::new(Timestamp(START)));
    let setup = Setup {
        clock: clock.clone(),
        settings: Settings {
            history_retention: Retention::Days(30),
            ..settings()
        },
        ..Setup::default()
    };
    lose_the_highest(setup.state.as_ref()).await;
    let port: Arc<dyn StatePort> = setup.state.clone();
    let fixture = Fixture::start_over(setup, GatedProtocol::open(), port).await;
    let is_after_the_first_pass = |sleeper: &bw_testkit::fakes::Sleeper| {
        sleeper.started == Duration::ZERO && sleeper.due >= Duration::from_secs(60)
    };
    assert!(
        within(clock.sleeping(is_after_the_first_pass)).await.is_some(),
        "no first pass"
    );

    let mut log = fixture.engine.warnings();

    let lines: Vec<String> = std::iter::from_fn(|| log.try_recv().ok()).collect();
    assert_eq!(rebuilt(&lines).len(), 1, "{lines:?}");
}
