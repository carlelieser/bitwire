//! What every window is told of a restart, and of Restart to update with
//! an update kept, when the stop fails or is slow (A-5, A-6): it restarts
//! before the stop; a stop that fails keeps the session, told again with
//! its generation; a restart pressed during a slow stop does nothing.

use std::future::ready;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use bitwire_desktop::link::{Owned, Reason};
use bitwire_desktop::session::{self, StopEngine, Stopping};
use bitwire_desktop::update::{Installation, Kept, Taken};
use serde_json::Value;
use tauri::test::MockRuntime;
use tauri::{App, AppHandle, Listener};
use tokio::sync::Notify;

use super::support::{FakeDesk, app_stopped_by, connect, engine};
use super::updating::{generation, with_a_stop_that_fails};

/// Each `engine-state` every window is told, as `{ kind, … }`.
pub(super) fn engine_states(app: &App<MockRuntime>) -> Arc<Mutex<Vec<Value>>> {
    let told: Arc<Mutex<Vec<Value>>> = Arc::new(Mutex::default());
    let heard = Arc::clone(&told);
    app.listen_any("engine-state", move |event| {
        let state: Value = serde_json::from_str(event.payload()).expect("an engine state");
        heard.lock().unwrap_or_else(PoisonError::into_inner).push(state);
    });
    told
}

fn kinds(told: &Mutex<Vec<Value>>) -> Vec<(String, Value)> {
    let told = told.lock().unwrap_or_else(PoisonError::into_inner);
    let kind = |state: &Value| state["kind"].as_str().unwrap_or_default().to_owned();
    told.iter()
        .map(|state| (kind(state), state["info"]["generation"].clone()))
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_restart_whose_stop_fails_is_told_restarting_then_connected_again_on_the_same_generation() {
    let told = Mutex::new(None);
    let (failed, reply, after) = with_a_stop_that_fails(async |app| {
        let states = engine_states(app);
        let restarted = session::restart(app.handle()).await;
        *told.lock().expect("told") = Some(kinds(&states));
        restarted.is_err_and(|failure| failure.reason == Reason::NotStopped)
    })
    .await;

    assert!(failed, "the restart was not refused as not stopped");
    assert!(reply.is_ok(), "the probe failed: {reply:?}");
    assert_eq!(after, 1);
    let told = told.into_inner().expect("told").expect("states");
    let expected = [
        ("restarting".to_owned(), Value::Null),
        ("connected".to_owned(), Value::from(1)),
    ];
    assert_eq!(told, expected);
}

/// An update kept, which installs nothing: what is asked of it.
#[derive(Default)]
pub(super) struct FakeKept {
    installed: AtomicUsize,
}

impl Kept<MockRuntime> for FakeKept {
    type Package = ();

    fn take(&self, _: &AppHandle<MockRuntime>, _: &Path) -> Result<Taken<()>, String> {
        Ok(Taken::Package(()))
    }

    fn install(&self, _: &AppHandle<MockRuntime>, (): ()) -> impl Future<Output = Result<(), String>> + Send {
        self.installed.fetch_add(1, Ordering::SeqCst);
        ready(Err("The update failed: a test installs nothing.".to_owned()))
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn restart_to_update_with_an_update_kept_and_a_stop_that_fails_leaves_a_call_out_its_real_reply() {
    let kept = FakeKept::default();
    let (failed, reply, after) = with_a_stop_that_fails(async |app| {
        matches!(
            session::update_from(app.handle(), &kept).await,
            Installation::Failed(_)
        )
    })
    .await;

    assert!(failed, "the update was not reported as failed");
    assert_eq!(
        kept.installed.load(Ordering::SeqCst),
        0,
        "installed though the engine still ran"
    );
    assert!(reply.is_ok(), "the probe failed: {reply:?}");
    assert_eq!(after, 1, "the session was given up though its engine still ran");
}

/// A stop whose first try waits for `go`, and that stops nothing: the
/// engine runs on, and the restart joins it again.
#[derive(Default)]
struct SlowStop {
    stops: AtomicUsize,
    stopping: Notify,
    go: Notify,
}

impl StopEngine for SlowStop {
    fn stop<'a>(&'a self, _: &'a Path, _: Option<&'a mut dyn Owned>) -> Stopping<'a> {
        Box::pin(async {
            if self.stops.fetch_add(1, Ordering::SeqCst) == 0 {
                self.stopping.notify_one();
                self.go.notified().await;
            }
            Ok(())
        })
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_restart_pressed_again_during_a_slow_stop_does_nothing() {
    let running = engine().await;
    let stopper = Arc::new(SlowStop::default());
    let app = app_stopped_by(
        &Arc::new(FakeDesk::default()),
        &running.data_dir,
        Box::new(Shared(Arc::clone(&stopper))),
    );
    connect(&app).await;
    let handle = app.handle().clone();
    let first = tokio::spawn(async move { session::restart(&handle).await });
    stopper.stopping.notified().await;

    let again = session::restart(app.handle());
    tokio::pin!(again);
    tokio::select! {
        biased;
        pressed = &mut again => panic!("the second press did not wait for the first: {:?}", pressed.map(|joined| joined.generation)),
        () = ready(()) => {}
    }
    stopper.go.notify_one();
    let first = first.await.expect("joined").expect("restarted");
    let again = again.await.expect("joined");

    assert_eq!(
        stopper.stops.load(Ordering::SeqCst),
        1,
        "the second press stopped the engine again"
    );
    assert_eq!((first.generation, again.generation), (2, 2));
    assert_eq!(generation(&app).await, 2);
    running.engine.shutdown().await;
}

/// The stop the test keeps a hold of.
struct Shared(Arc<SlowStop>);

impl StopEngine for Shared {
    fn stop<'a>(&'a self, data_dir: &'a Path, process: Option<&'a mut dyn Owned>) -> Stopping<'a> {
        self.0.stop(data_dir, process)
    }
}
