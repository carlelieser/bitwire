//! The engine mark `capture.connected`: each browser whose extension has
//! connected, with when it last did (FEATURES F-5.1, the browser step).

use std::collections::BTreeMap;
use std::sync::Arc;

use crate::support::{Fixture, GatedProtocol, Setup};
use bw_app::AppError;
use bw_core::ports::{StatePort, StateWrite};
use bw_core::time::Timestamp;
use bw_testkit::fakes::{MemoryState, PausedClock};

fn engine_at(state: &Arc<MemoryState>, clock: &Arc<PausedClock>) -> Setup {
    Setup {
        state: Arc::clone(state),
        ..Setup::on_clock(Arc::clone(clock))
    }
}

fn times(entries: &[(&str, i64)]) -> BTreeMap<String, Timestamp> {
    let entries = entries.iter().map(|(id, at)| ((*id).to_owned(), Timestamp(*at)));
    entries.collect()
}

#[tokio::test(start_paused = true)]
async fn a_connection_is_read_back_after_a_restart() {
    let state = Arc::new(MemoryState::default());
    let clock = Arc::new(PausedClock::with_wall_at(1_000));
    let fixture = Fixture::start_with(engine_at(&state, &clock), GatedProtocol::open()).await;
    assert_eq!(
        fixture.engine.browsers_connected().await.expect("read"),
        times(&[])
    );

    fixture
        .engine
        .note_browser_connected("chrome")
        .await
        .expect("note");

    drop(fixture);
    let restarted = Fixture::start_with(engine_at(&state, &clock), GatedProtocol::open()).await;
    let connected = restarted.engine.browsers_connected().await.expect("read");
    assert_eq!(connected, times(&[("chrome", 1_000)]));
}

#[tokio::test(start_paused = true)]
async fn a_later_connection_replaces_its_browsers_time_only() {
    let state = Arc::new(MemoryState::default());
    let clock = Arc::new(PausedClock::with_wall_at(1_000));
    let fixture = Fixture::start_with(engine_at(&state, &clock), GatedProtocol::open()).await;
    fixture
        .engine
        .note_browser_connected("chrome")
        .await
        .expect("note");
    clock.set_wall(1_500);
    fixture
        .engine
        .note_browser_connected("firefox")
        .await
        .expect("note");

    clock.set_wall(2_000);
    fixture
        .engine
        .note_browser_connected("chrome")
        .await
        .expect("note");

    let connected = fixture.engine.browsers_connected().await.expect("read");
    assert_eq!(connected, times(&[("chrome", 2_000), ("firefox", 1_500)]));
}

#[tokio::test(start_paused = true)]
async fn a_browser_id_that_is_not_one_is_refused() {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    let too_long = "a".repeat(65);

    for id in ["", "Chrome", "my browser", too_long.as_str()] {
        let refused = fixture.engine.note_browser_connected(id).await;

        assert!(
            matches!(refused, Err(AppError::InvalidInput(_))),
            "{id:?}: {refused:?}"
        );
    }
    assert_eq!(
        fixture.engine.browsers_connected().await.expect("read"),
        times(&[])
    );
}

#[tokio::test(start_paused = true)]
async fn a_mark_the_store_cannot_read_counts_as_none_and_is_mended() {
    let state = Arc::new(MemoryState::default());
    let write = StateWrite::PutSetting {
        key: "capture.connected".to_owned(),
        value: "not json".to_owned(),
    };
    state.commit(vec![write]).await.expect("store");
    let clock = Arc::new(PausedClock::with_wall_at(1_000));
    let fixture = Fixture::start_with(engine_at(&state, &clock), GatedProtocol::open()).await;
    let mut warnings = fixture.engine.warnings();

    assert_eq!(
        fixture.engine.browsers_connected().await.expect("read"),
        times(&[])
    );
    let warning = warnings.try_recv().expect("a warning");
    assert!(warning.starts_with("capture.connected "), "{warning}");

    fixture.engine.note_browser_connected("edge").await.expect("note");
    let connected = fixture.engine.browsers_connected().await.expect("read");
    assert_eq!(connected, times(&[("edge", 1_000)]));
}
