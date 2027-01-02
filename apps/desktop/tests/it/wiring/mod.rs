//! The shell's run-event handler and engine connection, on Tauri's mock
//! runtime against a real engine (ARCHITECTURE §13). Each wait is for an
//! engine event, so a no-op handler fails the assertion rather than hanging.

mod added;
mod count;
mod defaults_guard;
mod engine_exit;
mod installing;
mod kept_turn;
mod limits;
mod limits_paused;
mod logged_lines;
mod plugins;
mod restarting;
mod resynced;
mod support;
mod unknown_setup;
mod updating;

use std::sync::Arc;

use bitwire_desktop::notify::content::{Answer, Effect, Kind, Response, Switches};
use bitwire_desktop::session;
use bitwire_desktop::{clipboard, crash_reports, notify, on_run_event};
use serde_json::json;
use support::{FakeDesk, app, connect, engine, engine_events, engine_with, told_of};
use tauri::{Manager, RunEvent};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

const EARLIER_RUN: &str = "bitwire-0123456789abcdef0123456789abcdef";

async fn missing_file_server() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("listen");
    let address = format!("http://{}/missing.iso", listener.local_addr().expect("address"));
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let mut head = Vec::new();
            while !head.ends_with(b"\r\n\r\n") {
                head.push(stream.read_u8().await.expect("a request"));
            }
            let answer = b"HTTP/1.1 404 Not Found\r\ncontent-length: 0\r\nconnection: close\r\n\r\n";
            stream.write_all(answer).await.expect("an answer");
        }
    });
    address
}

#[test]
fn quitting_asks_the_system_to_remove_what_no_later_run_can_answer() {
    let desk = Arc::new(FakeDesk::default());
    let dir = tempfile::tempdir().expect("temp dir");
    let app = app(&desk, dir.path());

    on_run_event(app.handle(), RunEvent::Ready);
    let before_exit = desk.told().stops;
    on_run_event(app.handle(), RunEvent::Exit);

    assert_eq!((before_exit, desk.told().stops), (0, 1));
}

#[tokio::test(flavor = "multi_thread")]
async fn connecting_does_what_a_notification_asked_of_the_engine_before() {
    let running = engine().await;
    let desk = Arc::new(FakeDesk::default());
    let app = app(&desk, &running.data_dir);
    let open = Effect::OpenJob { id: "a".to_owned() };
    let answer = Answer {
        id: EARLIER_RUN.to_owned(),
        response: Response::Default,
        carried: Some(open.clone()),
        given: bitwire_desktop::activation::Given::None,
    };

    notify::answer(app.handle(), &answer);
    let before = desk.told().ran.clone();
    connect(&app).await;

    assert_eq!((before, desk.told().ran.clone()), (vec![], vec![open]));
    running.engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_clipboard_monitor_follows_the_engines_settings_once_connected() {
    let running = engine().await;
    let desk = Arc::new(FakeDesk::default());
    let app = app(&desk, &running.data_dir);
    let mut events = engine_events(&app);
    connect(&app).await;

    let patch = json!({ "clipboard.enabled": true, "clipboard.extensions": ["iso"] });
    session::request(app.handle(), "settings.patch", patch)
        .await
        .expect("patched");
    told_of(&mut events, |event| event["method"] == "settings.changed").await;

    let watching = app.state::<clipboard::Watching>().current();
    assert_eq!(watching, Some(vec!["iso".to_owned()]));
    running.engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_crash_report_hook_follows_the_engines_settings_once_connected() {
    let running = engine().await;
    let desk = Arc::new(FakeDesk::default());
    let app = app(&desk, &running.data_dir);
    let mut events = engine_events(&app);
    connect(&app).await;

    let patch = json!({ "telemetry.crash_reports": true });
    session::request(app.handle(), "settings.patch", patch)
        .await
        .expect("patched");
    told_of(&mut events, |event| event["method"] == "settings.changed").await;

    assert!(app.state::<crash_reports::Keeping>().is_on());
    running.engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_crash_report_hook_follows_a_setting_already_on_when_it_connects() {
    let running = engine_with(&[("telemetry.crash_reports", "true")]).await;
    let desk = Arc::new(FakeDesk::default());
    let app = app(&desk, &running.data_dir);

    connect(&app).await;
    let learned = session::settings_learned(app.handle()).await;

    assert!(learned, "connecting started no settings read");
    assert!(app.state::<crash_reports::Keeping>().is_on());
    running.engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_clipboard_monitor_follows_a_setting_already_on_when_it_connects() {
    let running = engine_with(&[("clipboard.enabled", "true"), ("clipboard.extensions", "iso")]).await;
    let desk = Arc::new(FakeDesk::default());
    let app = app(&desk, &running.data_dir);

    connect(&app).await;
    let learned = session::settings_learned(app.handle()).await;

    assert!(learned, "connecting started no settings read");
    assert_eq!(
        app.state::<clipboard::Watching>().current(),
        Some(vec!["iso".to_owned()])
    );
    running.engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_job_that_fails_while_nobody_looks_is_notified_once_connected() {
    let running = engine().await;
    let desk = Arc::new(FakeDesk::default());
    let app = app(&desk, &running.data_dir);
    notify::apply_switches(app.handle(), Switches::default());
    let mut events = engine_events(&app);
    connect(&app).await;

    let input = missing_file_server().await;
    session::request(app.handle(), "job.add", json!({ "inputs": [input] }))
        .await
        .expect("added");
    told_of(&mut events, |event| {
        event["method"] == "job.state" && event["params"]["current"] == "failed"
    })
    .await;

    let kinds: Vec<Kind> = desk.told().shown.iter().map(|shown| shown.kind).collect();
    assert_eq!(kinds, [Kind::Failed]);
    running.engine.shutdown().await;
}
