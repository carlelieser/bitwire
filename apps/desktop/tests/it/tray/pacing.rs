//! When the tray is drawn again, in paused time: a limit that changed shows
//! at once, while the rest still waits for the once-a-second redraw.

use std::time::Duration;

use bitwire_desktop::tray::Tray;
use bitwire_desktop::tray::limits::Limits;
use bw_core::api::Request;
use serde_json::json;
use tokio::time::{Instant, sleep, timeout};

const AT_ONCE: Duration = Duration::from_millis(100);

fn limits(download: u64) -> Request {
    serde_json::from_value(json!({
        "jsonrpc": "2.0",
        "method": "engine.limits",
        "params": { "seq": 1, "download": download },
    }))
    .expect("a notification")
}

#[tokio::test(start_paused = true)]
async fn a_limit_that_changed_is_drawn_within_100_ms_though_the_last_draw_was_just_now() {
    let tray = Tray::default();
    let began = Instant::now();

    let looked = async {
        tray.next_look().await;
        began.elapsed()
    };
    let engine_says = async {
        sleep(Duration::from_millis(10)).await;
        tray.follow_limits(&limits(10_000_000));
    };
    let (waited, ()) = tokio::join!(timeout(AT_ONCE, looked), engine_says);

    assert!(
        waited.is_ok(),
        "the menu still showed the old limit after {AT_ONCE:?}"
    );
}

#[tokio::test(start_paused = true)]
async fn a_limit_that_changed_while_drawing_is_drawn_without_waiting() {
    let tray = Tray::default();

    tray.follow_limits(&limits(10_000_000));

    assert!(timeout(AT_ONCE, tray.next_look()).await.is_ok());
}

#[tokio::test(start_paused = true)]
async fn an_item_chosen_in_the_menu_is_set_right_again_within_100_ms() {
    let tray = Tray::default();

    tray.refresh_now();

    assert!(timeout(AT_ONCE, tray.next_look()).await.is_ok());
}

#[tokio::test(start_paused = true)]
async fn other_changes_still_wait_for_the_once_a_second_redraw() {
    let tray = Tray::default();
    tray.refresh();
    let began = Instant::now();

    tray.next_look().await;

    assert_eq!(began.elapsed(), Duration::from_secs(1));
}

#[tokio::test(start_paused = true)]
async fn a_limit_that_did_not_change_draws_nothing_at_once() {
    let tray = Tray::default();
    tray.follow_limits(&limits(5_000_000));
    tray.next_look().await;

    tray.follow_limits(&limits(5_000_000));

    assert!(timeout(AT_ONCE, tray.next_look()).await.is_err());
}

#[tokio::test(start_paused = true)]
async fn an_urgent_request_right_after_a_draw_waits_for_the_gap() {
    let tray = Tray::default();

    tray.refresh_now();
    tray.next_look().await;

    tray.refresh_now();
    let began = Instant::now();
    let waited = timeout(AT_ONCE, tray.next_look()).await;

    assert!(waited.is_ok());
    assert!(
        began.elapsed() >= Duration::from_millis(50),
        "redrew after {:?}, before the gap",
        began.elapsed()
    );
}

#[tokio::test(start_paused = true)]
async fn set_limits_redraws_only_on_change() {
    let tray = Tray::default();

    tray.set_limits(Limits::default());
    assert!(timeout(AT_ONCE, tray.next_look()).await.is_err());

    tray.set_limits(Limits {
        current: Some(1_000_000),
        presets: vec![],
    });
    assert!(timeout(AT_ONCE, tray.next_look()).await.is_ok());

    tray.set_limits(Limits {
        current: Some(1_000_000),
        presets: vec![],
    });
    assert!(timeout(AT_ONCE, tray.next_look()).await.is_err());
}
