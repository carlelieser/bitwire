//! Start with default settings acts only on the failed start the window
//! that pressed it saw (#462): under the start lock, a session already open
//! or a newer state is left alone, `config.toml` with it, and only that
//! window is told why. Two windows share one shell: one restarts while the
//! other still shows Start failed. The engine is real; each start the
//! shell makes is scripted, and one can be held until the test lets it go.

use std::collections::VecDeque;
use std::future::ready;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use bitwire_desktop::link::{Failure, Folders, Owned, Reason};
use bitwire_desktop::session::defaults::engine_start_with_default_settings;
use bitwire_desktop::session::{self, Connection, StartEngine, Starting, StopEngine, Stopping};
use serde_json::{Value, json};
use tauri::test::MockRuntime;
use tauri::{App, Manager};
use tokio::sync::Notify;

use super::logged_lines::Captured;
use super::restarting::engine_states;
use super::support::{FakeDesk, Running, app_over, engine, join_running};
use super::updating::{asked, generation, held_server, probe};

const SETTINGS: &str = "[connections]\nper_job = 3\n";
const HELD_FOLDER: &str = "Another engine holds the data folder.";

pub(super) enum Outcome {
    Refuse(Failure),
    /// Joins the engine that runs.
    Join,
    /// Joins it once the test lets the start go.
    HeldJoin,
}

/// The shell's starts, each as scripted, in order.
#[derive(Default)]
pub(super) struct ScriptedStart {
    outcomes: Mutex<VecDeque<Outcome>>,
    starts: AtomicUsize,
    starting: Notify,
    go: Notify,
}

impl ScriptedStart {
    pub(super) fn of(outcomes: impl IntoIterator<Item = Outcome>) -> Arc<Self> {
        Arc::new(Self {
            outcomes: Mutex::new(outcomes.into_iter().collect()),
            ..Self::default()
        })
    }

    pub(super) fn starts(&self) -> usize {
        self.starts.load(Ordering::SeqCst)
    }

    /// Waits until a held start has begun.
    pub(super) async fn started_held(&self) {
        self.starting.notified().await;
    }

    /// Lets the held start go on.
    pub(super) fn go(&self) {
        self.go.notify_one();
    }

    fn next(&self) -> Option<Outcome> {
        self.outcomes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pop_front()
    }
}

/// The start the test keeps a hold of.
struct Shared(Arc<ScriptedStart>);

impl StartEngine for Shared {
    fn start<'a>(&'a self, folders: &'a Folders) -> Starting<'a> {
        Box::pin(async move {
            self.0.starts.fetch_add(1, Ordering::SeqCst);
            match self.0.next() {
                Some(Outcome::Refuse(failure)) => Err(failure),
                Some(Outcome::Join) => join_running(folders).await,
                Some(Outcome::HeldJoin) => {
                    self.0.starting.notify_one();
                    self.0.go.notified().await;
                    join_running(folders).await
                }
                None => Err(Failure::from("No start was scripted.".to_owned())),
            }
        })
    }
}

/// A stop that stops nothing: the engine runs on, and a restart joins it again.
struct NoStop;

impl StopEngine for NoStop {
    fn stop<'a>(&'a self, _: &'a Path, _: Option<&'a mut dyn Owned>) -> Stopping<'a> {
        Box::pin(ready(Ok(())))
    }
}

pub(super) fn invalid_settings() -> Outcome {
    Outcome::Refuse(Failure {
        cause: "Your settings are invalid: config.toml: connections.per_jobs is not a setting.".to_owned(),
        reason: Reason::InvalidConfiguration,
    })
}

pub(super) fn held_folder() -> Outcome {
    Outcome::Refuse(Failure::from(HELD_FOLDER.to_owned()))
}

/// The shell over the running engine, whose data folder holds a valid
/// `config.toml`, and the start that it makes.
pub(super) fn shell(running: &Running, start: &Arc<ScriptedStart>) -> App<MockRuntime> {
    shell_in(&running.data_dir, start)
}

/// As [`shell`], for the data folder `data_dir`, which exists.
pub(super) fn shell_in(data_dir: &Path, start: &Arc<ScriptedStart>) -> App<MockRuntime> {
    std::fs::write(data_dir.join("config.toml"), SETTINGS).expect("write config.toml");
    let folders = Some(Folders::in_data(data_dir.to_owned()));
    let connection = Connection::with_engine(folders, Box::new(Shared(Arc::clone(start))), Box::new(NoStop));
    app_over(&Arc::new(FakeDesk::default()), connection)
}

pub(super) fn settings_file(running: &Running) -> PathBuf {
    running.data_dir.join("config.toml")
}

/// The names of the files `config.toml` was set aside as.
pub(super) fn set_aside(running: &Running) -> Vec<String> {
    let entries = std::fs::read_dir(&running.data_dir).expect("data folder");
    let names = entries.map(|entry| {
        entry
            .expect("an entry")
            .file_name()
            .to_string_lossy()
            .into_owned()
    });
    names.filter(|name| name.starts_with("config.toml.")).collect()
}

/// What a window joining now is told when no session opens.
async fn not_open(app: &App<MockRuntime>) -> Value {
    let joined = session::engine_connect(app.handle().clone(), app.state::<Connection>()).await;
    serde_json::to_value(joined.err().expect("no session opens")).expect("JSON")
}

/// The generation of the Start failed a window joining now shows.
pub(super) async fn start_failed(app: &App<MockRuntime>) -> u64 {
    let told = not_open(app).await;
    assert_eq!(told["kind"], "failed", "{told}");
    told["generation"].as_u64().expect("a generation")
}

pub(super) async fn press(app: &App<MockRuntime>, seen_generation: u64) -> Value {
    let pressed = engine_start_with_default_settings(app.handle().clone(), seen_generation).await;
    serde_json::to_value(pressed.expect("answered")).expect("JSON")
}

fn told(states: &Mutex<Vec<Value>>) -> Vec<Value> {
    states.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_press_after_the_other_window_restarted_keeps_the_settings_and_the_calls_out() {
    let running = engine().await;
    let start = ScriptedStart::of([invalid_settings(), Outcome::Join, Outcome::Join]);
    let app = shell(&running, &start);
    let seen = start_failed(&app).await;
    session::restart(app.handle()).await.expect("restarted");
    let held = held_server().await;
    let mut probed = probe(&app, &held.input);
    asked(held.asked, &mut probed).await;
    let states = engine_states(&app);
    let lines = Captured::start();

    let pressed = press(&app, seen).await;
    held.answer.send(()).expect("the server waits");
    let reply = probed.await.expect("joined");

    assert_eq!(pressed, json!({ "kind": "skipped", "reason": "connected" }));
    assert_eq!(
        std::fs::read_to_string(settings_file(&running)).expect("config.toml"),
        SETTINGS
    );
    assert_eq!(set_aside(&running), Vec::<String>::new());
    assert!(reply.is_ok(), "the probe was cut: {reply:?}");
    assert_eq!(
        told(&states),
        Vec::<Value>::new(),
        "a window was told of the press"
    );
    assert_eq!((start.starts(), generation(&app).await), (2, 2));
    let line = "bitwire: start_with_defaults_skipped {reason: connected}".to_owned();
    assert!(lines.lines().contains(&line), "{:?}", lines.lines());
    running.engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_press_on_the_failed_start_still_shown_sets_the_settings_aside_and_starts() {
    let running = engine().await;
    let start = ScriptedStart::of([invalid_settings(), Outcome::Join]);
    let app = shell(&running, &start);
    let seen = start_failed(&app).await;
    let states = engine_states(&app);

    let pressed = press(&app, seen).await;

    let saved_as = pressed["savedAs"].as_str().expect("a name").to_owned();
    assert_eq!(
        (pressed["kind"].as_str(), pressed["info"]["generation"].as_u64()),
        (Some("started"), Some(2))
    );
    assert_eq!(set_aside(&running), std::slice::from_ref(&saved_as));
    assert!(!settings_file(&running).exists(), "config.toml was not set aside");
    let saved = std::fs::read_to_string(running.data_dir.join(saved_as)).expect("the file set aside");
    assert_eq!(saved, SETTINGS);
    let kinds: Vec<Value> = told(&states).iter().map(|state| state["kind"].clone()).collect();
    assert_eq!(kinds, [json!("restarting"), json!("connected")]);
    running.engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_newer_refusal_since_the_failed_start_seen_is_left_to_show_and_the_settings_kept() {
    let running = engine().await;
    let script = [invalid_settings(), Outcome::Join, held_folder(), Outcome::Join];
    let start = ScriptedStart::of(script);
    let app = shell(&running, &start);
    let seen = start_failed(&app).await;
    session::restart(app.handle()).await.expect("restarted");
    assert!(
        session::restart(app.handle()).await.is_err(),
        "the restart was not refused"
    );
    let states = engine_states(&app);
    let lines = Captured::start();

    let pressed = press(&app, seen).await;

    assert_eq!(pressed, json!({ "kind": "skipped", "reason": "newerRefusal" }));
    assert_eq!(
        std::fs::read_to_string(settings_file(&running)).expect("config.toml"),
        SETTINGS
    );
    assert_eq!(set_aside(&running), Vec::<String>::new());
    assert_eq!(
        told(&states),
        Vec::<Value>::new(),
        "a window was told of the press"
    );
    assert_eq!(start.starts(), 3, "the press started the engine");
    let shown = not_open(&app).await;
    assert_eq!(
        (shown["cause"].as_str(), shown["generation"].as_u64()),
        (Some(HELD_FOLDER), Some(3))
    );
    let line = "bitwire: start_with_defaults_skipped {reason: newer_refusal}".to_owned();
    assert!(lines.lines().contains(&line), "{:?}", lines.lines());
    running.engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_press_during_the_other_windows_start_waits_for_it_then_follows_what_it_left() {
    let running = engine().await;
    let start = ScriptedStart::of([invalid_settings(), Outcome::HeldJoin, Outcome::Join]);
    let app = shell(&running, &start);
    let seen = start_failed(&app).await;
    let handle = app.handle().clone();
    let restarting =
        tokio::spawn(async move { session::restart(&handle).await.map(|joined| joined.generation) });
    start.starting.notified().await;

    let pressed = press(&app, seen);
    tokio::pin!(pressed);
    tokio::select! {
        biased;
        answered = &mut pressed => panic!("the press did not wait for the start: {answered}"),
        () = ready(()) => {}
    }
    start.go.notify_one();
    let restarted = restarting.await.expect("joined").expect("restarted");
    let pressed = pressed.await;

    assert_eq!(pressed, json!({ "kind": "skipped", "reason": "connected" }));
    assert_eq!(
        std::fs::read_to_string(settings_file(&running)).expect("config.toml"),
        SETTINGS
    );
    assert_eq!(set_aside(&running), Vec::<String>::new());
    assert_eq!((restarted, start.starts(), generation(&app).await), (2, 2, 2));
    running.engine.shutdown().await;
}
