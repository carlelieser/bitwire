//! The main window's first showing (ARCHITECTURE §10.1). The window is created
//! hidden and shown once its page loads, or after [`SHOWING_PATIENCE`]. A
//! hidden start stays in the tray, and a request for the window ends that.

use std::sync::Arc;

use tauri::webview::PageLoadEvent;
use tauri::{AppHandle, Manager, Runtime};

use crate::activation::{Activation, Trigger};
use crate::appearance::{Asked, FirstAppearance, Pending, SHOWING_PATIENCE};
use crate::launch;
use crate::tray_host::TrayHost;
use crate::tray_watch;
use crate::window::{MAIN, set_dock, show, with_main};

pub fn first_appear<R: Runtime>(app: &AppHandle<R>, has_tray: bool) {
    let Some(Pending { given, .. }) = app
        .try_state::<FirstAppearance>()
        .and_then(|first| first.take_shown(has_tray))
    else {
        return;
    };
    show(app, &Activation::given(Trigger::Start, given));
}

/// On the main thread so nothing else there (settings, tray, Dock icon) comes
/// between the end of the first showing and the window showing.
fn first_appear_on_main<R: Runtime>(app: AppHandle<R>, has_tray: bool) {
    let target = app.clone();
    if target
        .run_on_main_thread(move || first_appear(&app, has_tray))
        .is_err()
    {
        crate::logged::said("can't show the main window");
    }
}

pub fn is_main_open<R: Runtime>(app: &AppHandle<R>, is_visible: bool) -> bool {
    let is_showing_due = app
        .try_state::<FirstAppearance>()
        .is_some_and(|first| first.is_window_due());
    launch::is_window_open(is_visible, is_showing_due)
}

pub fn is_first_showing_signal(label: &str, event: PageLoadEvent) -> bool {
    label == MAIN && event == PageLoadEvent::Finished
}

pub fn on_first_load<R: Runtime>(app: &AppHandle<R>) {
    if let Some(first) = app.try_state::<FirstAppearance>() {
        first.page_loaded();
    }
    first_appear(app, true);
}

pub fn before_first_appearance<R: Runtime>(app: &AppHandle<R>, host: Arc<dyn TrayHost>) {
    let Some(first) = app.try_state::<FirstAppearance>() else {
        return;
    };
    if first.is_hidden_pending() {
        with_main(app, |_| set_dock(app, false));
        tray_watch::hidden(app);
    } else {
        wait_for_page(app, &first);
    }
    tray_watch::follow(app, host);
}

fn wait_for_page<R: Runtime>(app: &AppHandle<R>, first: &FirstAppearance) {
    let (clock, app) = (first.clock(), app.clone());
    let deadline = clock.now() + SHOWING_PATIENCE;
    first.arm(deadline);
    first.keep_wait(tauri::async_runtime::spawn(async move {
        clock.sleep(deadline.saturating_duration_since(clock.now())).await;
        first_appear_on_main(app, true);
    }));
}

/// On a hidden start the request itself triggers the showing.
pub fn waits_for_first_appearance<R: Runtime>(app: &AppHandle<R>) -> bool {
    let Some(first) = app.try_state::<FirstAppearance>() else {
        return false;
    };
    match first.ask_for_window() {
        Asked::Nothing => false,
        Asked::Due => true,
        Asked::Turned if first.is_page_loaded() => {
            first_appear_on_main(app.clone(), true);
            true
        }
        Asked::Turned => {
            wait_for_page(app, &first);
            true
        }
    }
}
