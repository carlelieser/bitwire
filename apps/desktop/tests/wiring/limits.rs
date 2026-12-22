//! The tray's speed limit menu against a real engine.

use std::sync::Arc;

use bitwire_desktop::session;
use bitwire_desktop::tray::limits::Limits;
use bitwire_desktop::tray::on_menu;
use bitwire_desktop::{limit_window, tray::Tray};
use serde_json::json;
use tauri::{Listener, Manager};
use tokio::sync::mpsc;

use crate::support::{FakeDesk, app, connect, engine};

/// The tray has read the engine's settings: the presets are the defaults then.
fn is_loaded(limits: &Limits) -> bool {
    !limits.presets.is_empty()
}

#[tokio::test(flavor = "multi_thread")]
async fn the_tray_menu_follows_the_engines_speed_limit_once_connected() {
    let running = engine().await;
    let desk = Arc::new(FakeDesk::default());
    let app = app(&desk, &running.data_dir);
    let mut limits = app.state::<Tray>().limits();
    connect(&app).await;
    limits.wait_for(is_loaded).await.expect("loaded");

    let patch = json!({ "limits.download": "5MB", "limits.presets": ["2MB", "7MB"] });
    session::request(app.handle(), "settings.patch", patch)
        .await
        .expect("patched");
    let seen = limits
        .wait_for(|seen| seen.current == Some(5_000_000) && seen.presets == [2_000_000, 7_000_000])
        .await;

    assert!(seen.is_ok());
    running.engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn choosing_a_speed_limit_in_the_tray_menu_sets_it_in_the_engine() {
    let running = engine().await;
    let desk = Arc::new(FakeDesk::default());
    let app = app(&desk, &running.data_dir);
    let mut limits = app.state::<Tray>().limits();
    connect(&app).await;
    limits.wait_for(is_loaded).await.expect("loaded");

    on_menu(app.handle(), "limit:7000000");
    let set = limits
        .wait_for(|seen| seen.current == Some(7_000_000))
        .await
        .is_ok();
    on_menu(app.handle(), "limit:off");
    let removed = limits.wait_for(|seen| seen.current.is_none()).await.is_ok();

    assert_eq!((set, removed), (true, true));
    running.engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn choosing_custom_in_the_tray_menu_opens_the_speed_limit_window() {
    let desk = Arc::new(FakeDesk::default());
    let dir = tempfile::tempdir().expect("temp dir");
    let app = app(&desk, dir.path());
    let (sender, mut created) = mpsc::unbounded_channel();
    app.listen_any("tauri://window-created", move |event| {
        drop(sender.send(event.payload().to_owned()));
    });

    on_menu(app.handle(), "limit-custom");
    created.recv().await.expect("a window was created");

    assert!(app.get_webview_window(limit_window::LABEL).is_some());
}
