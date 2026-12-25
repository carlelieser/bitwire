//! The main window never stays hidden in the tray with no tray host to bring
//! it back (ARCHITECTURE §10.1, A-73). Whenever it is hidden there, by a
//! hidden start or by the person, and no host is there, or the host goes,
//! the window comes back [`SHOWING_PATIENCE`](crate::SHOWING_PATIENCE)
//! later unless a host is there by then. The tray host is followed for as
//! long as the app runs; the rule is [`Watch`].

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use bw_core::ports::ClockPort;
use tauri::{AppHandle, Manager, Runtime};

use crate::activation::{Activation, Trigger};
use crate::appearance::FirstAppearance;
use crate::first_showing::first_appear;
use crate::tray_host::TrayHost;
use crate::window::show;

mod watch;

pub use watch::Watch;

/// Managed as app state: the rule's state, on the shell's clock.
pub struct TrayWatch {
    watch: Mutex<Watch>,
    clock: Arc<dyn ClockPort>,
    /// The wait's deadline, told at each change.
    deadline: tokio::sync::watch::Sender<Option<Instant>>,
}

impl TrayWatch {
    pub fn new(clock: Arc<dyn ClockPort>) -> Self {
        Self {
            watch: Mutex::new(Watch::default()),
            clock,
            deadline: tokio::sync::watch::Sender::new(None),
        }
    }

    fn watch(&self) -> MutexGuard<'_, Watch> {
        self.watch.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// When the window comes back unless a host is there first.
    pub fn deadline(&self) -> Option<Instant> {
        self.watch().deadline()
    }

    /// Ends once nothing waits.
    pub async fn settled(&self) {
        drop(self.deadline.subscribe().wait_for(Option::is_none).await);
    }

    fn change<T>(&self, change: impl FnOnce(&mut Watch, Instant) -> T) -> T {
        let now = self.clock.now();
        let mut watch = self.watch();
        let changed = change(&mut watch, now);
        self.deadline.send_replace(watch.deadline());
        changed
    }

    fn left(&self) -> Option<Duration> {
        let deadline = self.deadline()?;
        Some(deadline.saturating_duration_since(self.clock.now()))
    }
}

/// The main window was hidden in the tray.
pub(crate) fn hidden<R: Runtime>(app: &AppHandle<R>) {
    if let Some(tray) = app.try_state::<TrayWatch>() {
        tray.change(Watch::hidden);
    }
}

/// The main window shows.
pub(crate) fn shown<R: Runtime>(app: &AppHandle<R>) {
    if let Some(tray) = app.try_state::<TrayWatch>() {
        tray.change(|watch, _| watch.shown());
    }
}

/// Follows `host` and the wait, for as long as the app runs.
pub(crate) fn follow<R: Runtime>(app: &AppHandle<R>, host: Arc<dyn TrayHost>) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move { keep_watch(&app, host.as_ref()).await });
}

async fn keep_watch<R: Runtime>(app: &AppHandle<R>, host: &dyn TrayHost) {
    let Some(tray) = app.try_state::<TrayWatch>() else {
        return;
    };
    let mut changes = tray.deadline.subscribe();
    loop {
        let left = tray.left();
        tokio::select! {
            is_host = host.next() => tray.change(|watch, now| watch.told(is_host, now)),
            () = until(tray.clock.as_ref(), left) => {
                if tray.change(|watch, now| watch.is_over(now)) {
                    bring_back_on_main(app);
                }
            }
            changed = changes.changed() => {
                if changed.is_err() {
                    return;
                }
            }
        }
    }
}

/// Ends `left` from now on `clock`; never when nothing waits.
async fn until(clock: &dyn ClockPort, left: Option<Duration>) {
    match left {
        Some(left) => clock.sleep(left).await,
        None => std::future::pending().await,
    }
}

fn bring_back_on_main<R: Runtime>(app: &AppHandle<R>) {
    let target = app.clone();
    if app.run_on_main_thread(move || bring_back(&target)).is_err() {
        crate::logged::said("can't show the main window");
    }
}

/// The window comes back: as its first showing while it has not shown
/// since this start, with the start's token; else raised for the tray's
/// going.
fn bring_back<R: Runtime>(app: &AppHandle<R>) {
    let is_first = app
        .try_state::<FirstAppearance>()
        .is_some_and(|first| first.is_pending());
    if is_first {
        first_appear(app, false);
    } else {
        show(app, &Activation::by(Trigger::TrayLost));
    }
}
