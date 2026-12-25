//! The main window, which hides instead of closing while the tray icon
//! stands in for it (FEATURES §5 "Tray and menu bar"), and first shows once
//! its page has loaded (ARCHITECTURE §10.1).

use std::future::Future;
use std::sync::atomic::{AtomicBool, Ordering};

use tauri::webview::PageLoadEvent;
use tauri::{AppHandle, Manager, Runtime, WebviewWindow, Window, WindowEvent};

use crate::activation::{self, Activation, Trigger};
use crate::appearance::{Asked, FirstAppearance, PAGE_PATIENCE, Pending};
use crate::launch::{self, Appearance};
use crate::notify;
use crate::shell_settings::ShellSettings;
use crate::tray::Tray;

pub const MAIN: &str = "main";

/// *Always show in Dock*; off means only while the main window is open.
pub struct Dock {
    is_always_shown: AtomicBool,
    /// Whether the Dock icon was last asked to show; macOS alone has one.
    is_shown: AtomicBool,
}

impl Default for Dock {
    fn default() -> Self {
        Self {
            is_always_shown: AtomicBool::new(false),
            is_shown: AtomicBool::new(true),
        }
    }
}

impl Dock {
    pub fn is_shown(&self) -> bool {
        self.is_shown.load(Ordering::Relaxed)
    }
}

pub fn main<R: Runtime>(app: &AppHandle<R>) -> Option<WebviewWindow<R>> {
    app.get_webview_window(MAIN)
}

pub fn is_main_focused<R: Runtime>(app: &AppHandle<R>) -> bool {
    main(app).is_some_and(|window| window.is_focused().unwrap_or(false))
}

/// Whether the person is looking at the main window: shown, not minimized, and focused.
pub fn is_main_attended<R: Runtime>(app: &AppHandle<R>) -> bool {
    main(app).is_some_and(|window| {
        let is_shown = window.is_visible().unwrap_or(false) && !window.is_minimized().unwrap_or(true);
        is_shown && window.is_focused().unwrap_or(false)
    })
}

/// Opens the main window, or brings it forward. Whatever shows it first
/// ends this start's own first showing of it.
pub fn show<R: Runtime>(app: &AppHandle<R>, activation: &Activation) {
    if let Some(first) = app.try_state::<FirstAppearance>() {
        drop(first.take());
    }
    with_main(app, |window| {
        set_dock(app, true)?;
        window.unminimize()?;
        window.show()?;
        activation::bring_forward(window, activation)
    });
}

/// The main window, created hidden, first shows here, with the token this
/// start was given: when its page has loaded, or after [`PAGE_PATIENCE`]
/// without that. A hidden start leaves it hidden where a tray icon can bring
/// it back. Once the window has shown, by this or anything earlier, nothing
/// more happens.
pub fn first_appear<R: Runtime>(app: &AppHandle<R>, has_tray: bool) {
    let Some(Pending { is_hidden, given }) =
        app.try_state::<FirstAppearance>().and_then(|first| first.take())
    else {
        return;
    };
    if launch::first_appearance(is_hidden, has_tray) == Appearance::Shown {
        show(app, &Activation::given(Trigger::Start, given));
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

/// The main page has loaded: the window first shows, asking `tray_check`
/// whether a tray icon can stand in for it only when the start is hidden.
/// The showing waits on the main thread, so it runs off the async workers.
pub async fn on_first_load<R: Runtime, F: Future<Output = bool>>(
    app: AppHandle<R>,
    tray_check: impl FnOnce() -> F,
) {
    let is_hidden = app
        .try_state::<FirstAppearance>()
        .is_some_and(|first| first.is_hidden_pending());
    let has_tray = if is_hidden { tray_check().await } else { true };
    drop(tauri::async_runtime::spawn_blocking(move || first_appear(&app, has_tray)).await);
}

/// At setup: a hidden start keeps the Dock icon hidden with the window; any
/// other waits for its page at most [`PAGE_PATIENCE`].
pub fn before_first_appearance<R: Runtime>(app: &AppHandle<R>) {
    let Some(first) = app.try_state::<FirstAppearance>() else {
        return;
    };
    if first.is_hidden_pending() {
        with_main(app, |_| set_dock(app, false));
    } else {
        wait_for_page(app, &first);
    }
}

/// Shows the window [`PAGE_PATIENCE`] from now on the start's clock, unless
/// it has shown by then.
fn wait_for_page<R: Runtime>(app: &AppHandle<R>, first: &FirstAppearance) {
    let (clock, app) = (first.clock(), app.clone());
    let deadline = clock.now() + PAGE_PATIENCE;
    first.keep_deadline(tauri::async_runtime::spawn(async move {
        clock.sleep(deadline.saturating_duration_since(clock.now())).await;
        drop(tauri::async_runtime::spawn_blocking(move || first_appear(&app, true)).await);
    }));
}

/// A request to show something in the main window before it first shows
/// waits for that showing, which a hidden start then makes too; `false`
/// once the window's first showing is over.
pub fn waits_for_first_appearance<R: Runtime>(app: &AppHandle<R>) -> bool {
    let Some(first) = app.try_state::<FirstAppearance>() else {
        return false;
    };
    match first.ask_for_window() {
        Asked::Nothing => false,
        Asked::Due => true,
        Asked::Turned => {
            wait_for_page(app, &first);
            true
        }
    }
}

/// A second start of the app brings the main window forward, with the
/// activation token it passed on, unless it asked for no window; its other
/// arguments are unused.
pub fn on_second_start<R: Runtime>(app: &AppHandle<R>, argv: Vec<String>) {
    let start = activation::second_start(argv);
    if !start.is_hidden {
        show(app, &start.activation);
    }
}

pub fn toggle<R: Runtime>(app: &AppHandle<R>) {
    let is_open = main(app).is_some_and(|window| {
        window.is_visible().unwrap_or(false) && !window.is_minimized().unwrap_or(false)
    });
    if is_open {
        hide(app);
    } else {
        show(app, &Activation::by(Trigger::Tray));
    }
}

fn hide<R: Runtime>(app: &AppHandle<R>) {
    with_main(app, |window| {
        window.hide()?;
        set_dock(app, false)
    });
}

/// A window that gains focus stops asking for attention. Keeps the main
/// window when the user closes it: hidden, or minimized where no tray icon
/// could bring it back.
pub fn on_window_event<R: Runtime>(window: &Window<R>, event: &WindowEvent) {
    if let WindowEvent::Focused(true) = event {
        stop_asking_for_attention(window);
    }
    if window.label() != MAIN {
        return;
    }
    let app = window.app_handle().clone();
    match event {
        WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            tauri::async_runtime::spawn(async move {
                if has_tray().await {
                    hide(&app);
                } else {
                    with_main(&app, WebviewWindow::minimize);
                }
            });
        }
        WindowEvent::Focused(true) | WindowEvent::ThemeChanged(_) => app.state::<Tray>().refresh(),
        _ => {}
    }
}

fn stop_asking_for_attention<R: Runtime>(window: &Window<R>) {
    let Some(window) = window.app_handle().get_webview_window(window.label()) else {
        return;
    };
    if activation::on_focused(&window).is_err() {
        eprintln!(
            "bitwire: the {} window can't stop asking for attention",
            window.label()
        );
    }
}

/// Every window applies the client settings it loads or changes.
#[tauri::command]
pub fn apply_shell_settings(app: AppHandle, settings: ShellSettings) {
    app.state::<Tray>().show_speed(settings.show_speed);
    app.state::<Dock>()
        .is_always_shown
        .store(settings.always_in_dock, Ordering::Relaxed);
    notify::apply_switches(&app, settings.notifications);
    with_main(&app, |window| {
        set_dock(&app, is_main_open(&app, window.is_visible()?))
    });
}

/// The main window shows the sidebar view with this stored key.
#[tauri::command]
pub fn view_shown(app: AppHandle, key: String) {
    app.state::<Tray>().set_shown_view(key);
}

/// Whether this desktop shows tray icons.
#[tauri::command]
pub async fn has_tray() -> bool {
    #[cfg(target_os = "linux")]
    return crate::tray_host::is_present().await;
    #[cfg(not(target_os = "linux"))]
    true
}

fn with_main<R: Runtime>(app: &AppHandle<R>, change: impl FnOnce(&WebviewWindow<R>) -> tauri::Result<()>) {
    if let Some(Err(error)) = main(app).map(|window| change(&window)) {
        eprintln!("bitwire: can't change the main window: {error}");
    }
}

/// Shows the Dock icon while the main window is open or *Always show in
/// Dock* is on, and hides it otherwise.
fn set_dock<R: Runtime>(app: &AppHandle<R>, is_window_open: bool) -> tauri::Result<()> {
    let dock = app.state::<Dock>();
    let is_shown = is_window_open || dock.is_always_shown.load(Ordering::Relaxed);
    dock.is_shown.store(is_shown, Ordering::Relaxed);
    #[cfg(target_os = "macos")]
    app.set_dock_visibility(is_shown)?;
    Ok(())
}
