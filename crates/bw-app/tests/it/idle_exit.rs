//! Idle exit (ARCHITECTURE §2): with no client and no work for
//! `engine.idle_exit`, the engine's idle wait ends; a client starts it over.

use std::sync::Arc;
use std::time::Duration;

use crate::support::gated_state::GatedState;
use crate::support::idle::{GRACE, IdleWait, idle_settings};
use crate::support::{Fixture, GatedProtocol, Setup};
use bw_app::Settings;
use bw_testkit::fakes::MemoryState;
use tokio::sync::broadcast;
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

/// An engine whose state fails the next reads of the queues, from when
/// its last client left.
struct Left {
    _fixture: Fixture,
    wait: IdleWait,
    at: Instant,
    warnings: broadcast::Receiver<String>,
}

/// The idle wait is held by a client until the engine has settled, so only
/// the idle wait reads the queues once the client leaves.
async fn left_with_failing_reads(failures: usize) -> Left {
    let state = Arc::new(MemoryState::default());
    let port = Arc::new(GatedState::new(Arc::clone(&state)));
    let setup = Setup {
        state,
        settings: idle_settings(),
        ..Setup::default()
    };
    let fixture = Fixture::start_over(setup, GatedProtocol::open(), port.clone()).await;
    let wait = IdleWait::start(&fixture.engine, 1);
    sleep(GRACE).await;
    let warnings = fixture.engine.warnings();
    port.fail_next_queues_reads(failures);
    wait.clients.send_replace(0);
    Left {
        _fixture: fixture,
        wait,
        at: Instant::now(),
        warnings,
    }
}

#[tokio::test(start_paused = true)]
async fn a_failed_read_while_deciding_is_tried_again_a_second_later() {
    let mut left = left_with_failing_reads(1).await;

    let ended = left.wait.ended_at().await;

    assert_eq!(ended - left.at, Duration::from_secs(1) + GRACE);
    let warning = left.warnings.try_recv().expect("the failure is logged");
    assert!(warning.ends_with("(internal: io)"), "{warning}");
}

/// Eight reads in a row fail: the engine looks again after 1, 2, 4, 8, 16
/// and 32 seconds, then each minute, and logs the streak once.
#[tokio::test(start_paused = true)]
async fn a_streak_of_failed_reads_backs_off_to_a_minute_and_is_logged_once() {
    let mut left = left_with_failing_reads(8).await;

    let ended = left.wait.ended_at().await;

    let read_at = Duration::from_secs(1 + 2 + 4 + 8 + 16 + 32 + 60 + 60);
    assert_eq!(ended - left.at, read_at + GRACE);
    assert!(left.warnings.try_recv().is_ok(), "the streak was not logged");
    assert!(
        left.warnings.try_recv().is_err(),
        "the streak was logged more than once"
    );
}
