//! The failures in a row that make Start failed, and the generation every
//! start attempt is given (#652, #656). The person's own Restart engine, or
//! a Start with default settings that starts the engine, starts the count
//! again; the shell's own reconnects, an update, a skipped press and Start
//! failed itself do not. A session that ends early is a real engine that
//! exits as a process does, so the shell's own wait on the connection ends
//! the session, and what the windows are told is read from `engine-state`.

use std::future::ready;
use std::sync::{Arc, Mutex, PoisonError};

use bitwire_desktop::session::{self, Connection};
use serde_json::{Value, json};
use tauri::test::MockRuntime;
use tauri::{App, Manager};
use tokio::sync::oneshot;

use super::defaults_guard::{
    Outcome, ScriptedStart, held_folder, invalid_settings, press, set_aside, settings_file, shell, shell_in,
    start_failed,
};
use super::restarting::{FakeKept, engine_states};
use super::support::engine;
use super::updating::{Exiting, engine_that_exits};

const SETTINGS: &str = "[connections]\nper_job = 3\n";

fn joins(count: usize) -> Vec<Outcome> {
    std::iter::repeat_with(|| Outcome::Join).take(count).collect()
}

fn told(states: &Mutex<Vec<Value>>) -> Vec<Value> {
    states.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

/// A shell whose engines are real and each end as a process ends.
struct Shell {
    app: App<MockRuntime>,
    start: Arc<ScriptedStart>,
    states: Arc<Mutex<Vec<Value>>>,
    dir: tempfile::TempDir,
    engine: Option<Exiting>,
}

impl Shell {
    fn new(script: Vec<Outcome>) -> Self {
        let dir = tempfile::tempdir().expect("temp dir");
        let data_dir = dir.path().join("data");
        std::fs::create_dir(&data_dir).expect("data folder");
        let start = ScriptedStart::of(script);
        let app = shell_in(&data_dir, &start);
        let states = engine_states(&app);
        Self {
            app,
            start,
            states,
            dir,
            engine: None,
        }
    }

    async fn engine_up(&mut self) {
        let (started, running) = oneshot::channel();
        self.engine = Some(engine_that_exits(self.dir.path().to_owned(), started));
        running.await.expect("started");
    }

    /// The engine exits, and a call finds its connection closed; the kind
    /// of the last state every window was told.
    async fn end_engine(&mut self) -> String {
        let engine = self.engine.take().expect("an engine runs");
        engine.exit.send(()).expect("the engine waits");
        engine.thread.join().expect("exited");
        let called = session::call(self.app.handle(), "job.list").await;
        assert!(called.is_err(), "a call to an engine that exited was answered");
        told(&self.states)
            .last()
            .and_then(|state| state["kind"].as_str())
            .unwrap_or_default()
            .to_owned()
    }

    /// A window reconnects to a new engine, which exits at once.
    async fn early_end(&mut self) -> String {
        self.engine_up().await;
        drop(session::engine_connect(self.app.handle().clone(), self.app.state::<Connection>()).await);
        self.end_engine().await
    }

    fn config(&self) -> std::io::Result<String> {
        std::fs::read_to_string(self.dir.path().join("data").join("config.toml"))
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn three_early_ends_in_a_row_with_the_shells_own_reconnects_between_are_start_failed() {
    let mut shell = Shell::new(joins(3));

    let ends = [
        shell.early_end().await,
        shell.early_end().await,
        shell.early_end().await,
    ];

    assert_eq!(ends, ["stopped", "stopped", "failed"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn after_a_restart_engine_press_one_early_end_is_failure_1_and_not_start_failed() {
    let mut shell = Shell::new(joins(3));
    shell.early_end().await;
    shell.early_end().await;
    shell.engine_up().await;
    session::restart(shell.app.handle()).await.expect("restarted");

    let ended = shell.end_engine().await;

    assert_eq!(ended, "stopped");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_restart_engine_press_gives_the_start_the_full_sequence_again() {
    let mut shell = Shell::new(joins(5));
    shell.early_end().await;
    shell.early_end().await;
    shell.engine_up().await;
    session::restart(shell.app.handle()).await.expect("restarted");

    let ends = [
        shell.end_engine().await,
        shell.early_end().await,
        shell.early_end().await,
    ];

    assert_eq!(ends, ["stopped", "stopped", "failed"]);
}

/// During a window's reconnect, which the start holds until the test lets
/// it go, the press has run up to its wait for the session when the start
/// goes on: the press is polled once before.
#[tokio::test(flavor = "multi_thread")]
async fn a_restart_engine_press_during_an_automatic_restart_joins_it_and_starts_the_count_again() {
    let mut script = joins(2);
    script.extend([Outcome::HeldJoin, Outcome::Join]);
    let mut shell = Shell::new(script);
    shell.early_end().await;
    shell.early_end().await;
    shell.engine_up().await;
    let handle = shell.app.handle().clone();
    let reconnect = tokio::spawn(async move {
        let joined = session::engine_connect(handle.clone(), handle.state::<Connection>()).await;
        joined.map(|joined| joined.generation).ok()
    });
    shell.start.started_held().await;

    let pressing = shell.app.handle().clone();
    let pressed = session::restart(&pressing);
    tokio::pin!(pressed);
    tokio::select! {
        biased;
        answered = &mut pressed => panic!("the press did not wait for the restart: {:?}", answered.map(|joined| joined.generation)),
        () = ready(()) => {}
    }
    shell.start.go();
    let reconnected = reconnect.await.expect("joined");
    let pressed = pressed.await.expect("joined").generation;
    let ended = shell.end_engine().await;

    assert_eq!((reconnected, pressed, shell.start.starts()), (Some(3), 3, 3));
    assert_eq!(ended, "stopped");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_start_with_default_settings_that_starts_the_engine_starts_the_count_again() {
    let mut script = joins(2);
    script.extend([invalid_settings(), Outcome::Join]);
    let mut shell = Shell::new(script);
    shell.early_end().await;
    shell.early_end().await;
    let seen = start_failed(&shell.app).await;
    shell.engine_up().await;
    let pressed = press(&shell.app, seen).await;

    let ended = shell.end_engine().await;

    assert_eq!(pressed["kind"], "started", "{pressed}");
    assert_eq!(ended, "stopped");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_press_that_is_skipped_and_an_update_leave_the_count_as_it_was() {
    let mut script = joins(2);
    script.extend([invalid_settings(), held_folder(), Outcome::Join]);
    let mut shell = Shell::new(script);
    shell.early_end().await;
    shell.early_end().await;
    let seen = start_failed(&shell.app).await;
    let kept = FakeKept::default();
    session::update_from(shell.app.handle(), &kept).await;

    let pressed = press(&shell.app, seen).await;
    shell.engine_up().await;
    session::update_from(shell.app.handle(), &kept).await;
    let ended = shell.end_engine().await;

    assert_eq!(pressed, json!({ "kind": "skipped", "reason": "newerRefusal" }));
    assert_eq!(shell.config().expect("config.toml"), SETTINGS);
    assert_eq!(ended, "failed");
}

/// The generation of each Start failed the windows were told.
fn failed_generations(states: &Mutex<Vec<Value>>) -> Vec<u64> {
    let failed = |state: &&Value| state["kind"] == "failed";
    let all = told(states);
    all.iter()
        .filter(failed)
        .filter_map(|state| state["generation"].as_u64())
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn every_start_that_fails_carries_the_number_of_its_attempt() {
    let running = engine().await;
    let start = ScriptedStart::of([invalid_settings(), held_folder(), held_folder()]);
    let app = shell(&running, &start);
    let states = engine_states(&app);
    start_failed(&app).await;
    for _ in 0..2 {
        assert!(
            session::restart(app.handle()).await.is_err(),
            "the restart was not refused"
        );
    }

    assert_eq!(failed_generations(&states), [1, 2, 3]);
    running.engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refusal_of_the_data_folder_that_replaces_the_config_refusal_leaves_the_press_a_no_op() {
    let running = engine().await;
    let start = ScriptedStart::of([invalid_settings(), held_folder()]);
    let app = shell(&running, &start);
    let seen = start_failed(&app).await;
    assert!(
        session::restart(app.handle()).await.is_err(),
        "the restart was not refused"
    );

    let pressed = press(&app, seen).await;

    assert_eq!(pressed, json!({ "kind": "skipped", "reason": "newerRefusal" }));
    let kept = std::fs::read_to_string(settings_file(&running));
    assert_eq!(kept.expect("config.toml"), SETTINGS);
    assert_eq!(set_aside(&running), Vec::<String>::new());
    running.engine.shutdown().await;
}
