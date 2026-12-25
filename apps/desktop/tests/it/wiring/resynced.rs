//! The shell's own followers after `events.resync`: what they last heard
//! may be older than the engine's settings, as when a change came while the
//! events stream was down, so they read the settings again (A-2).
//!
//! The shell is told the setting is on, as the stream told it before it
//! went down, while the engine has it off, as it was turned off meanwhile.

use std::sync::Arc;

use bitwire_desktop::session::events::{EventsLink, Windows};
use bitwire_desktop::{clipboard, crash_reports, session};
use bw_core::api::Request;
use serde_json::json;
use tauri::Manager;

use super::support::{FakeDesk, app, connect, engine};

fn resync() -> Request {
    Request {
        jsonrpc: "2.0".into(),
        id: None,
        method: "events.resync".into(),
        params: json!({ "seq": 0 }),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn crash_reports_turned_off_while_the_stream_was_down_are_off_after_the_reopen() {
    let running = engine().await;
    let desk = Arc::new(FakeDesk::default());
    let app = app(&desk, &running.data_dir);
    connect(&app).await;
    assert!(
        session::settings_learned(app.handle()).await,
        "connecting read no settings"
    );
    app.state::<crash_reports::Keeping>().changed(true);
    let windows = Windows::new(app.handle().clone(), running.data_dir.clone());

    windows.deliver(resync());
    let reread = windows.reread().await;

    assert!(reread, "the resync started no settings read");
    assert!(
        !app.state::<crash_reports::Keeping>().is_on(),
        "crash reports are still on"
    );
    running.engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_clipboard_watch_turned_off_while_the_stream_was_down_is_off_after_the_reopen() {
    let running = engine().await;
    let desk = Arc::new(FakeDesk::default());
    let app = app(&desk, &running.data_dir);
    connect(&app).await;
    assert!(
        session::settings_learned(app.handle()).await,
        "connecting read no settings"
    );
    app.state::<clipboard::Watching>()
        .changed(Some(vec!["iso".to_owned()]));
    let windows = Windows::new(app.handle().clone(), running.data_dir.clone());

    windows.deliver(resync());
    let reread = windows.reread().await;

    assert!(reread, "the resync started no settings read");
    assert_eq!(app.state::<clipboard::Watching>().current(), None);
    running.engine.shutdown().await;
}
