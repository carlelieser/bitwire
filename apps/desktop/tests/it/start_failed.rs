//! Start failed is the shell's (#433): a start that fails is told to every
//! window, with its cause and the generation of its start attempt, and a
//! window that joins meanwhile is told it, with no start tried again. The
//! start fails as the system gives the shell no folders, before any engine
//! is started, and is numbered all the same (#652).

use std::sync::{Arc, Mutex, PoisonError};

use bitwire_desktop::session::{self, Connection};
use bitwire_desktop::tray::Tray;
use bitwire_desktop::update::Updates;
use serde_json::{Value, json};
use tauri::test::{MockRuntime, mock_builder, mock_context, noop_assets};
use tauri::{App, Listener, Manager};

fn app() -> App<MockRuntime> {
    let app = mock_builder().build(mock_context(noop_assets())).expect("app");
    app.manage(Connection::new(None));
    app.manage(Tray::default());
    app.manage(Updates::default());
    app
}

/// Each `engine-state` every window is told.
fn engine_states(app: &App<MockRuntime>) -> Arc<Mutex<Vec<Value>>> {
    let told: Arc<Mutex<Vec<Value>>> = Arc::default();
    let heard = Arc::clone(&told);
    app.listen_any("engine-state", move |event| {
        let state: Value = serde_json::from_str(event.payload()).expect("an engine state");
        heard.lock().unwrap_or_else(PoisonError::into_inner).push(state);
    });
    told
}

fn told(states: &Mutex<Vec<Value>>) -> Vec<Value> {
    states.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

/// What a window joining now is told, when no session opens.
async fn joined(app: &App<MockRuntime>) -> Option<Value> {
    let joined = session::engine_connect(app.handle().clone(), app.state::<Connection>()).await;
    joined
        .err()
        .map(|refused| serde_json::to_value(refused).expect("JSON"))
}

fn start_failed() -> Value {
    json!({
        "kind": "failed",
        "cause": "Bitwire can't find its folders.",
        "reason": "other",
        "generation": 1,
    })
}

#[tokio::test]
async fn a_start_that_fails_is_told_to_every_window_with_its_cause_and_generation() {
    let app = app();
    let states = engine_states(&app);

    let refused = joined(&app).await;

    assert_eq!(refused, Some(start_failed()));
    assert_eq!(told(&states), [start_failed()]);
}

#[tokio::test]
async fn a_window_joining_during_start_failed_is_told_it_and_no_start_is_tried() {
    let app = app();
    let states = engine_states(&app);
    joined(&app).await;

    let refused = joined(&app).await;

    assert_eq!(refused, Some(start_failed()));
    assert_eq!(told(&states), [start_failed()], "a start was tried again");
}
