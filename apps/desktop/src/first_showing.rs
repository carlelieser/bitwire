//! The main window's first showing (ARCHITECTURE §10.1). The window is
//! created hidden. A start that shows it waits for its page, at most
//! [`SHOWING_PATIENCE`]. A hidden start keeps it hidden in the tray, which
//! [`crate::tray_watch`] keeps from staying so with no tray host. A request
//! for the window ends a hidden start's wait: at once once the page has
//! loaded. Each showing runs on the main thread, as one step with the end
//! of the first showing.

use std::sync::Arc;

use tauri::webview::PageLoadEvent;
use tauri::{AppHandle, Manager, Runtime};

use crate::activation::{Activation, Trigger};
use crate::appearance::{Asked, FirstAppearance, Pending, SHOWING_PATIENCE};
use crate::launch;
use crate::tray_host::TrayHost;
use crate::tray_watch;
use crate::window::{MAIN, set_dock, show, with_main};

/// The main window first shows here, with the token this start was given,
/// unless the start is hidden and `has_tray`, which leaves its request
/// pending. Once the window has shown, by this or anything earlier, nothing
/// more happens.
pub fn first_appear<R: Runtime>(app: &AppHandle<R>, has_tray: bool) {
    let Some(Pending { given, .. }) = app
        .try_state::<FirstAppearance>()
        .and_then(|first| first.take_shown(has_tray))
    else {
        return;
    };
    show(app, &Activation::given(Trigger::Start, given));
}

/// [`first_appear`] on the main thread, so nothing that runs there (the
/// page applying its settings, the tray, the Dock icon) comes between the
/// end of the first showing and the window showing.
fn first_appear_on_main<R: Runtime>(app: AppHandle<R>, has_tray: bool) {
    let target = app.clone();
    if target
        .run_on_main_thread(move || first_appear(&app, has_tray))
        .is_err()
    {
        crate::logged::said("can't show the main window");
    }
}

/// Whether the main window counts as open for the Dock icon: shown, as
/// `is_visible` says, or about to be by this start's first showing.
pub fn is_main_open<R: Runtime>(app: &AppHandle<R>, is_visible: bool) -> bool {
    let is_showing_due = app
        .try_state::<FirstAppearance>()
        .is_some_and(|first| first.is_window_due());
    launch::is_window_open(is_visible, is_showing_due)
}

/// Whether this page load is the one the main window first shows after.
pub fn is_first_showing_signal(label: &str, event: PageLoadEvent) -> bool {
    label == MAIN && event == PageLoadEvent::Finished
}

/// The main page has loaded, on the main thread: the window first shows,
/// unless the start is hidden, which the page load plays no part in.
pub fn on_first_load<R: Runtime>(app: &AppHandle<R>) {
    if let Some(first) = app.try_state::<FirstAppearance>() {
        first.page_loaded();
    }
    first_appear(app, true);
}

/// At setup: a hidden start keeps the window and the Dock icon hidden, in
/// the tray; any other waits for its page. Either way the tray watch
/// follows `host` from now on.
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

/// Shows the window [`SHOWING_PATIENCE`] from now on the start's clock,
/// unless it has shown by then.
fn wait_for_page<R: Runtime>(app: &AppHandle<R>, first: &FirstAppearance) {
    let (clock, app) = (first.clock(), app.clone());
    let deadline = clock.now() + SHOWING_PATIENCE;
    first.arm(deadline);
    first.keep_wait(tauri::async_runtime::spawn(async move {
        clock.sleep(deadline.saturating_duration_since(clock.now())).await;
        first_appear_on_main(app, true);
    }));
}

/// A request to show something in the main window before it first shows
/// waits for that showing. One while a hidden start keeps the window
/// hidden makes the showing: at once once the page has loaded, else when
/// it loads, within [`SHOWING_PATIENCE`]. `false` once the window has
/// shown.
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
