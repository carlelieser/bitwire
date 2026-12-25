//! What **Restart to update** leaves in the update status, whatever the
//! update session finds (P-147, #459): an install that works leaves the
//! status alone; a kept update that fails its check, or an install that
//! fails, leaves Failed with its reason; a press with nothing kept says
//! nothing and never puts Idle over Failed.

use std::future::{Future, ready as resolved};
use std::path::Path;
use std::sync::Arc;

use bitwire_desktop::link::Owned;
use bitwire_desktop::session::{StopEngine, Stopping};
use bitwire_desktop::update::{self, Kept, KeptPackage, Status, Taken, Updates};
use tauri::test::MockRuntime;
use tauri::{App, AppHandle, Manager};

use super::support::{FakeDesk, Running, app_stopped_by, connect, engine};

const DAMAGED: &str = "The downloaded update was damaged. Check again.";
const NO_INSTALL: &str = "The update failed: a test installs nothing.";

/// An engine that stops at once, and stays where it is.
struct Stops;

impl StopEngine for Stops {
    fn stop<'a>(&'a self, _: &'a Path, _: Option<&'a mut dyn Owned>) -> Stopping<'a> {
        Box::pin(async { Ok(()) })
    }
}

/// An engine that does not stop.
struct StaysUp;

impl StopEngine for StaysUp {
    fn stop<'a>(&'a self, _: &'a Path, _: Option<&'a mut dyn Owned>) -> Stopping<'a> {
        Box::pin(async { Err("The engine didn't stop in time.".to_owned()) })
    }
}

/// An update kept (or none), whose install ends as `install` says.
struct FakeKept {
    is_kept: bool,
    install: Result<(), String>,
}

impl Kept<MockRuntime> for FakeKept {
    type Package = ();

    fn take(&self, _: &AppHandle<MockRuntime>, _: &Path) -> Result<Taken<()>, String> {
        Ok(if self.is_kept {
            Taken::Package(())
        } else {
            Taken::Nothing
        })
    }

    fn install(&self, _: &AppHandle<MockRuntime>, (): ()) -> impl Future<Output = Result<(), String>> + Send {
        resolved(self.install.clone())
    }
}

fn kept(install: Result<(), String>) -> FakeKept {
    FakeKept {
        is_kept: true,
        install,
    }
}

fn none_kept() -> FakeKept {
    FakeKept {
        is_kept: false,
        install: Err(NO_INSTALL.to_owned()),
    }
}

fn status(app: &App<MockRuntime>) -> Status {
    update::update_status(app.state::<Updates>())
}

/// The app of an engine that `stopper` stops, showing `before`.
async fn showing(stopper: Box<dyn StopEngine>, before: Status) -> (App<MockRuntime>, Running) {
    let running = engine().await;
    let app = app_stopped_by(&Arc::new(FakeDesk::default()), &running.data_dir, stopper);
    connect(&app).await;
    update::set(app.handle(), before);
    (app, running)
}

fn ready() -> Status {
    Status::Ready {
        version: "1.1.0".to_owned(),
    }
}

fn failed(cause: &str) -> Status {
    Status::Failed {
        cause: cause.to_owned(),
    }
}

/// N1: an install that works is as it was before.
#[tokio::test(flavor = "multi_thread")]
async fn an_install_that_works_leaves_the_status_and_says_nothing() {
    let (app, running) = showing(Box::new(Stops), ready()).await;

    let pressed = update::install(app.handle(), &kept(Ok(()))).await;

    assert_eq!(pressed, Ok(()));
    assert_eq!(status(&app), ready());
    running.engine.shutdown().await;
}

/// N2: the kept update fails its check.
#[tokio::test(flavor = "multi_thread")]
async fn a_kept_update_that_fails_its_check_says_damaged_and_leaves_failed_with_that() {
    let (app, running) = showing(Box::new(Stops), ready()).await;
    let folder = running.data_dir.join("updates");
    std::fs::create_dir_all(&folder).expect("folder");
    std::fs::write(folder.join("release.json"), "not a release").expect("release");
    std::fs::write(folder.join("package"), "not a package").expect("package");

    let pressed = update::install(app.handle(), &KeptPackage).await;

    assert_eq!(pressed, Err(DAMAGED.to_owned()));
    assert_eq!(status(&app), failed(DAMAGED));
    assert!(!folder.exists(), "the damaged update is kept");
    running.engine.shutdown().await;
}

/// N3: an install that fails for another reason keeps its own reason.
#[tokio::test(flavor = "multi_thread")]
async fn an_install_that_fails_leaves_failed_with_its_own_reason() {
    let (app, running) = showing(Box::new(Stops), ready()).await;

    let pressed = update::install(app.handle(), &kept(Err(NO_INSTALL.to_owned()))).await;

    assert_eq!(pressed, Err(NO_INSTALL.to_owned()));
    assert_eq!(status(&app), failed(NO_INSTALL));
    running.engine.shutdown().await;
}

/// N3: so does one whose engine did not stop.
#[tokio::test(flavor = "multi_thread")]
async fn an_install_whose_engine_does_not_stop_leaves_failed_with_that_reason() {
    let (app, running) = showing(Box::new(StaysUp), ready()).await;

    let pressed = update::install(app.handle(), &kept(Ok(()))).await;

    let cause = "The engine didn't stop in time.";
    assert_eq!(pressed, Err(cause.to_owned()));
    assert_eq!(status(&app), failed(cause));
    running.engine.shutdown().await;
}

/// N4: a press after a failure finds nothing kept.
#[tokio::test(flavor = "multi_thread")]
async fn a_press_with_nothing_kept_says_nothing_and_keeps_failed() {
    let (app, running) = showing(Box::new(Stops), failed(NO_INSTALL)).await;

    let pressed = update::install(app.handle(), &none_kept()).await;

    assert_eq!(pressed, Ok(()));
    assert_eq!(status(&app), failed(NO_INSTALL));
    running.engine.shutdown().await;
}

/// N4: a press that raced a removal of the kept update: nothing is ready
/// any more, so the button gives way to **Check now**.
#[tokio::test(flavor = "multi_thread")]
async fn a_press_with_nothing_kept_while_ready_says_nothing_and_stops_offering_the_restart() {
    let (app, running) = showing(Box::new(Stops), ready()).await;

    let pressed = update::install(app.handle(), &none_kept()).await;

    assert_eq!(pressed, Ok(()));
    assert_eq!(status(&app), Status::Idle);
    running.engine.shutdown().await;
}
