//! Idle exit (ARCHITECTURE §2): with no client and no work for
//! `engine.idle_exit`, the engine's idle wait ends; a client starts it over.

mod support;

use std::sync::Arc;
use std::time::Duration;

use bw_app::Settings;
use bw_testkit::fakes::MemoryState;
use support::gated_state::GatedState;
use support::idle::{GRACE, IdleWait, idle_settings};
use support::{Fixture, GatedProtocol, Setup};
use tokio::time::{Instant, sleep};

async fn idle_engine(settings: Settings) -> Fixture {
    let setup = Setup {
        settings,
        ..Setup::default()
    };
    Fixture::start_with(setup, GatedProtocol::open()).await
}

#[tokio::test(start_paused = true)]
async fn an_idle_engine_is_done_after_exactly_the_grace_period() {
    let fixture = idle_engine(idle_settings()).await;
    let start = Instant::now();

    let ended = IdleWait::start(&fixture.engine, 0).ended_at().await;

    assert_eq!(ended - start, GRACE);
}

#[tokio::test(start_paused = true)]
async fn a_connected_client_holds_it_and_the_grace_counts_from_its_leaving() {
    let fixture = idle_engine(idle_settings()).await;
    let start = Instant::now();
    let wait = IdleWait::start(&fixture.engine, 1);

    sleep(GRACE * 5).await;
    wait.clients.send_replace(0);

    assert_eq!(wait.ended_at().await - start, GRACE * 6);
}

#[tokio::test(start_paused = true)]
async fn a_client_during_the_grace_starts_it_over() {
    let fixture = idle_engine(idle_settings()).await;
    let start = Instant::now();
    let wait = IdleWait::start(&fixture.engine, 0);

    sleep(GRACE / 2).await;
    wait.clients.send_replace(1);
    sleep(Duration::from_secs(1)).await;
    wait.clients.send_replace(0);

    let left_at = GRACE / 2 + Duration::from_secs(1);
    assert_eq!(wait.ended_at().await - start, left_at + GRACE);
}

#[tokio::test(start_paused = true)]
async fn never_is_never_done() {
    let fixture = idle_engine(Settings {
        idle_exit: None,
        ..idle_settings()
    })
    .await;

    let mut wait = IdleWait::start(&fixture.engine, 0);

    assert!(wait.is_still_waiting().await, "an engine set to never exited");
}

/// The grace ends while the last look at the engine's work waits; a
/// client accepted meanwhile is counted before the wait decides.
#[tokio::test(start_paused = true)]
async fn a_client_counted_as_the_grace_ends_keeps_the_engine() {
    let state = Arc::new(MemoryState::default());
    let port = Arc::new(GatedState::new(Arc::clone(&state)));
    let setup = Setup {
        state,
        settings: idle_settings(),
        ..Setup::default()
    };
    let fixture = Fixture::start_over(setup, GatedProtocol::open(), port.clone()).await;
    let start = Instant::now();
    let wait = IdleWait::start(&fixture.engine, 0);
    sleep(GRACE / 2).await;
    port.hold_next_queues_read();

    port.read_held().await;
    wait.clients.send_replace(1);
    port.release();
    sleep(GRACE).await;
    wait.clients.send_replace(0);

    let left_at = GRACE * 2;
    assert_eq!(wait.ended_at().await - start, left_at + GRACE);
}
