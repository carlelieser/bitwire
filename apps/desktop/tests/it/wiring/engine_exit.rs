//! How the engine the shell started ended, as Start failed tells it when
//! the engine keeps stopping (#604, #652): from the shell's own wait on the
//! process, capped at 5 s. Each start joins a real engine that exits as a
//! process does, and hands the shell a fake process whose end the test
//! decides, which the shell waits on through its port as it does a real
//! one; the shell's clock moves only where the test moves it.

use std::io;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};

use bitwire_desktop::link::{EXIT_WITHIN, Exit, Folders, Owned, Process};
use bitwire_desktop::session::{self, Connection, LinkStop, StartEngine, Starting};
use bw_core::ports::ClockPort;
use serde_json::{Value, json};
use tauri::test::MockRuntime;
use tauri::{App, Manager};
use tokio::sync::oneshot;

use super::restarting::engine_states;
use super::support::{FakeDesk, app_over, join_running};
use super::updating::{Exiting, engine_that_exits};
use crate::clock::ManualClock;

/// Windows' code for a process that ended on an access violation.
const ACCESS_VIOLATION: u32 = 0xC000_0005;
const FIRST_PID: u32 = 4120;

/// An engine process that ends when the test sends how; never before.
struct FakeProcess {
    id: u32,
    ends: Receiver<Exit>,
    ended: Option<Exit>,
}

impl Owned for FakeProcess {
    fn has_ended(&mut self) -> io::Result<bool> {
        if self.ended.is_none() {
            self.ended = self.ends.try_recv().ok();
        }
        Ok(self.ended.is_some())
    }
}

impl Process for FakeProcess {
    fn id(&self) -> u32 {
        self.id
    }

    fn wait(&mut self) -> io::Result<Exit> {
        match self.ended {
            Some(ended) => Ok(ended),
            None => self.ends.recv().map_err(|_| io::ErrorKind::BrokenPipe.into()),
        }
    }

    fn reap(self: Box<Self>) {}
}

/// The shell's starts: each joins the engine that runs and gives the shell
/// a fake process, numbered from [`FIRST_PID`].
#[derive(Default)]
struct FakeStart {
    started: AtomicU32,
    ends: Mutex<Vec<Sender<Exit>>>,
}

impl FakeStart {
    /// Ends the process of start `index`, from 0, as `exit`.
    fn end(&self, index: usize, exit: Exit) {
        let ends = self.ends.lock().unwrap_or_else(PoisonError::into_inner);
        ends[index].send(exit).expect("the process waits");
    }

    /// Lets every wait on a process that never ended return.
    fn end_all(&self) {
        self.ends.lock().unwrap_or_else(PoisonError::into_inner).clear();
    }
}

struct Shared(Arc<FakeStart>);

impl StartEngine for Shared {
    fn start<'a>(&'a self, folders: &'a Folders) -> Starting<'a> {
        Box::pin(async move {
            let (client, info, _) = join_running(folders).await?;
            let (end, ends) = channel();
            let mut kept = self.0.ends.lock().unwrap_or_else(PoisonError::into_inner);
            kept.push(end);
            let id = FIRST_PID + self.0.started.fetch_add(1, Ordering::SeqCst);
            let ended = None;
            let process: Box<dyn Process> = Box::new(FakeProcess { id, ends, ended });
            Ok((client, info, Some(process)))
        })
    }
}

struct Shell {
    app: App<MockRuntime>,
    start: Arc<FakeStart>,
    clock: Arc<ManualClock>,
    states: Arc<Mutex<Vec<Value>>>,
    dir: tempfile::TempDir,
}

impl Shell {
    fn new() -> Self {
        let dir = tempfile::tempdir().expect("temp dir");
        let data_dir = dir.path().join("data");
        std::fs::create_dir(&data_dir).expect("data folder");
        let start = Arc::new(FakeStart::default());
        let clock = Arc::new(ManualClock::new());
        let folders = Some(Folders::in_data(data_dir));
        let starter = Box::new(Shared(Arc::clone(&start)));
        let timed: Arc<dyn ClockPort> = Arc::clone(&clock) as _;
        let connection = Connection::with_engine(folders, starter, Box::new(LinkStop)).timed_by(timed);
        let app = app_over(&Arc::new(FakeDesk::default()), connection);
        let states = engine_states(&app);
        Self {
            app,
            start,
            clock,
            states,
            dir,
        }
    }

    /// A window connects, which starts a new engine, and the engine is up.
    async fn connect(&self) -> Exiting {
        let (started, running) = oneshot::channel();
        let engine = engine_that_exits(self.dir.path().to_owned(), started);
        running.await.expect("started");
        let joined = session::engine_connect(self.app.handle().clone(), self.app.state::<Connection>()).await;
        joined.expect("connected");
        engine
    }

    /// The engine exits, and a call finds its connection closed.
    async fn end(&self, engine: Exiting) {
        engine.exit.send(()).expect("the engine waits");
        engine.thread.join().expect("exited");
        let called = session::call(self.app.handle(), "job.list").await;
        assert!(called.is_err(), "a call to an engine that exited was answered");
    }

    /// Two sessions that end soon after connecting, and a third that has connected.
    async fn third_session(&self) -> Exiting {
        for _ in 0..2 {
            let engine = self.connect().await;
            self.end(engine).await;
        }
        self.connect().await
    }

    /// The last state every window was told.
    fn told(&self) -> Value {
        let states = self.states.lock().unwrap_or_else(PoisonError::into_inner);
        states.last().cloned().expect("a state")
    }
}

fn keeps_stopping(ended_by: &Value, has_crash_report: bool) -> Value {
    json!({
        "kind": "failed",
        "cause": "",
        "reason": "engineKeepsStopping",
        "generation": 3,
        "endedBy": ended_by,
        "hasCrashReport": has_crash_report,
    })
}

/// An end with this exit code, as any system gives it.
fn exit_code(code: i32) -> Exit {
    Exit {
        code: Some(code),
        signal: None,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_third_early_end_tells_the_exit_code_of_the_engine_the_shell_started_and_its_crash_report() {
    let shell = Shell::new();
    let engine = shell.third_session().await;
    let crashes = shell.dir.path().join("data").join("crashes");
    std::fs::create_dir(&crashes).expect("crashes folder");
    std::fs::write(crashes.join(format!("1766590212-{}-0.json", FIRST_PID + 2)), "{}").expect("a report");
    shell.start.end(2, exit_code(3));

    shell.end(engine).await;

    let ended_by = json!({ "kind": "exit", "code": 3 });
    assert_eq!(shell.told(), keeps_stopping(&ended_by, true));
}

#[tokio::test(flavor = "multi_thread")]
async fn an_engine_that_crashed_on_windows_tells_its_exit_code_and_no_signal() {
    let shell = Shell::new();
    let engine = shell.third_session().await;
    shell.start.end(2, exit_code(ACCESS_VIOLATION.cast_signed()));

    shell.end(engine).await;

    let ended_by = json!({ "kind": "exit", "code": -1_073_741_819 });
    assert_eq!(shell.told(), keeps_stopping(&ended_by, false));
}

/// The process never ends while the test runs, so the wait can only end at
/// the cap, which is the one sleep on the shell's clock.
#[tokio::test(flavor = "multi_thread")]
async fn an_engine_that_has_not_exited_5_s_after_its_session_ended_is_told_as_unknown() {
    let shell = Shell::new();
    let engine = shell.third_session().await;
    let mut waits = Vec::new();

    let clock = Arc::clone(&shell.clock);
    clock.run(shell.end(engine), |wake| waits.push(wake)).await;

    assert_eq!(waits, [EXIT_WITHIN]);
    assert_eq!(shell.told(), keeps_stopping(&json!({ "kind": "unknown" }), false));
    shell.start.end_all();
}
