//! The tray's speed limit menu against a real engine. Each wait is for an
//! event the engine sends whatever the code under test does, and the
//! assertion follows it, so a handler that does nothing fails the assertion.

use std::sync::Arc;

use bitwire_desktop::limit_window;
use bitwire_desktop::link;
use bitwire_desktop::session;
use bitwire_desktop::tray::{Tray, choose};
use serde_json::{Value, json};
use tauri::Manager;
use tauri::test::MockRuntime;

use super::support::{FakeDesk, app, connect, engine};

async fn limit_in_effect(app: &tauri::AppHandle<MockRuntime>) -> Option<String> {
    let settings = session::request(app, "settings.get", Value::Null)
        .await
        .expect("settings");
    settings["limits.download"].as_str().map(str::to_owned)
}

#[tokio::test(flavor = "multi_thread")]
async fn the_tray_follows_what_the_engine_says_of_its_limits() {
    let running = engine().await;
    let desk = Arc::new(FakeDesk::default());
    let app = app(&desk, &running.data_dir);
    let mut events = link::open_events(&running.data_dir).await.expect("events");
    connect(&app).await;
    // Not the app's own, which its connection keeps current by itself.
    let tray = Tray::default();

    let patch = json!({ "limits.download": "5MB", "limits.presets": ["2MB", "7MB"] });
    session::request(app.handle(), "settings.patch", patch)
        .await
        .expect("patched");
    // The engine's next event ends the wait, however the tray took the first.
    session::request(app.handle(), "settings.patch", json!({ "update.check": false }))
        .await
        .expect("patched");
    while let Ok(event) = events.notification().await {
        tray.follow_limits(&event);
        if event.method == "settings.changed" && event.params["settings"]["update.check"] == false {
            break;
        }
    }

    let seen = tray.limits().borrow().clone();
    assert_eq!(
        (seen.current, seen.presets),
        (Some(5_000_000), vec![2_000_000, 7_000_000])
    );
    running.engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn choosing_a_speed_limit_in_the_tray_menu_sets_it_in_the_engine() {
    let running = engine().await;
    let desk = Arc::new(FakeDesk::default());
    let app = app(&desk, &running.data_dir);
    connect(&app).await;

    choose(app.handle(), "limit:7000000").await.expect("chosen");
    let set = limit_in_effect(app.handle()).await;
    choose(app.handle(), "limit:off").await.expect("chosen");
    let removed = limit_in_effect(app.handle()).await;

    assert_eq!((set.as_deref(), removed), (Some("7MB"), None));
    running.engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn choosing_custom_in_the_tray_menu_opens_the_speed_limit_window() {
    let desk = Arc::new(FakeDesk::default());
    let dir = tempfile::tempdir().expect("temp dir");
    let app = app(&desk, dir.path());

    choose(app.handle(), "limit-custom").await.expect("chosen");

    assert!(app.get_webview_window(limit_window::LABEL).is_some());
}

// A native check item checks itself on a click; one pass sets them all anew.
#[tokio::test(start_paused = true)]
async fn choosing_a_limit_item_sets_every_check_right_again_at_once() {
    let desk = Arc::new(FakeDesk::default());
    let dir = tempfile::tempdir().expect("temp dir");
    let app = app(&desk, dir.path());
    let tray = app.state::<Tray>();

    // No engine is connected, so the limit is refused; the checks are not left.
    let _ = choose(app.handle(), "limit:7000000").await;

    assert!(
        tokio::time::timeout(std::time::Duration::from_millis(100), tray.next_look())
            .await
            .is_ok()
    );
}

#[tokio::test(start_paused = true)]
async fn choosing_custom_sets_every_check_right_again_at_once() {
    let desk = Arc::new(FakeDesk::default());
    let dir = tempfile::tempdir().expect("temp dir");
    let app = app(&desk, dir.path());
    let tray = app.state::<Tray>();

    choose(app.handle(), "limit-custom").await.expect("chosen");

    assert!(
        tokio::time::timeout(std::time::Duration::from_millis(100), tray.next_look())
            .await
            .is_ok()
    );
}
