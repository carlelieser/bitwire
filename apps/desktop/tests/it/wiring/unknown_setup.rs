//! Pause all and Resume all act at once while the page has not said
//! whether the welcome flow shows (#596): they change no view, so the setup
//! hold never takes them. The engine is real, with a download held at a
//! server that answers only when told, so it is unfinished whatever the
//! timing; each assertion follows a list the engine answered after the
//! tray's call returned.

use std::sync::Arc;

use bitwire_desktop::setup_state::{Held, SetupState};
use bitwire_desktop::tray::{Chosen, choose};
use serde_json::json;
use tauri::Manager;
use tauri::test::MockRuntime;

use super::support::{FakeDesk, app, connect, engine};
use super::updating::held_server;
use crate::clock::ManualClock;

/// The state of the one download the engine lists.
async fn state(app: &tauri::App<MockRuntime>) -> String {
    let listed = bitwire_desktop::session::request(app.handle(), "job.list", json!({})).await;
    let listed = listed.expect("listed");
    listed["jobs"][0]["state"].as_str().expect("a state").to_owned()
}

#[tokio::test(flavor = "multi_thread")]
async fn pause_all_and_resume_all_before_any_setup_state_act_at_once_and_hold_nothing() {
    let running = engine().await;
    let app = app(&Arc::new(FakeDesk::default()), &running.data_dir);
    app.manage(SetupState::new(Arc::new(ManualClock::new())));
    connect(&app).await;
    let held = held_server().await;
    let inputs = json!({ "inputs": [held.input] });
    let added = bitwire_desktop::session::request(app.handle(), "job.add", inputs).await;
    added.expect("added");
    held.asked.await.expect("asked");

    let paused = choose(app.handle(), "pause-all").await;
    let after_pause = state(&app).await;
    let resumed = choose(app.handle(), "resume-all").await;
    let after_resume = state(&app).await;

    assert_eq!((paused, resumed), (Ok(Chosen::Done), Ok(Chosen::Done)));
    assert_eq!(after_pause, "paused");
    assert_ne!(after_resume, "paused");
    assert_eq!(app.state::<SetupState>().set_open(false), Vec::<Held>::new());
    drop(held.answer);
    running.engine.shutdown().await;
}
