//! The main window never stays hidden in the tray with no tray host to bring
//! it back (ARCHITECTURE §10.1): with none, it comes back after
//! [`SHOWING_PATIENCE`](crate::SHOWING_PATIENCE). The rule is [`Watch`].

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

pub struct TrayWatch {
    watch: Mutex<Watch>,
    clock: Arc<dyn ClockPort>,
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

    pub fn deadline(&self) -> Option<Instant> {
        self.watch().deadline()
    }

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

pub(crate) fn hidden<R: Runtime>(app: &AppHandle<R>) {
    if let Some(tray) = app.try_state::<TrayWatch>() {
        tray.change(Watch::hidden);
    }
}

pub(crate) fn shown<R: Runtime>(app: &AppHandle<R>) {
    if let Some(tray) = app.try_state::<TrayWatch>() {
        tray.change(|watch, _| watch.shown());
    }
}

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
                if !end_wait_on_main(app).await {
                    return;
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

async fn until(clock: &dyn ClockPort, left: Option<Duration>) {
    match left {
        Some(left) => clock.sleep(left).await,
        None => std::future::pending().await,
    }
}

/// One step on the main thread, so no show or hide by the person comes between
/// ending the wait and bringing the window back. `false` once the event loop is gone.
async fn end_wait_on_main<R: Runtime>(app: &AppHandle<R>) -> bool {
    let (ran, has_run) = tokio::sync::oneshot::channel();
    let target = app.clone();
    let posted = app.run_on_main_thread(move || {
        end_wait(&target);
        let _ = ran.send(());
    });
    if posted.is_err() {
        crate::logged::said("can't show the main window");
        return false;
    }
    has_run.await.is_ok()
}

fn end_wait<R: Runtime>(app: &AppHandle<R>) {
    let is_over = app
        .try_state::<TrayWatch>()
        .is_some_and(|tray| tray.change(|watch, now| watch.is_over(now)));
    if is_over {
        bring_back(app);
    }
}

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
