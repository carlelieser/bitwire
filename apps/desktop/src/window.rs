//! The main window, which hides instead of closing while the tray icon
//! stands in for it (FEATURES §5 "Tray and menu bar"), and first shows once
//! its page has loaded (ARCHITECTURE §10.1).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

use tauri::{AppHandle, Manager, Runtime, WebviewWindow, Window, WindowEvent};

use crate::activation::{self, Activation, Trigger};
use crate::launch::{self, Appearance};
use crate::notify;
use crate::shell_settings::ShellSettings;
use crate::tray::Tray;

pub const MAIN: &str = "main";

/// *Always show in Dock*; off means only while the main window is open.
#[derive(Default)]
pub struct Dock {
    is_always_shown: AtomicBool,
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

/// Opens the main window, or brings it forward.
pub fn show<R: Runtime>(app: &AppHandle<R>, activation: &Activation) {
    with_main(app, |window| {
        set_dock(app, true)?;
        window.unminimize()?;
        window.show()?;
        activation::bring_forward(window, activation)
    });
}

/// This start's request for the main window, until its page first loads.
pub struct FirstAppearance {
    pending: Mutex<Option<Pending>>,
}

struct Pending {
    is_hidden: bool,
    token: Option<String>,
}

impl FirstAppearance {
    /// `token` is the activation token this start was given.
    pub fn new(is_hidden: bool, token: Option<String>) -> Self {
        let pending = Pending { is_hidden, token };
        Self {
            pending: Mutex::new(Some(pending)),
        }
    }

    fn take(&self) -> Option<Pending> {
        self.pending.lock().unwrap_or_else(PoisonError::into_inner).take()
    }
}

/// The main window is created hidden and first shows here, when its page has
/// loaded, so it never shows blank, with the token this start was given. A
/// hidden start leaves it hidden where a tray icon can bring it back. Later
/// loads change nothing.
pub fn first_appear<R: Runtime>(app: &AppHandle<R>, has_tray: bool) {
    let Some(Pending { is_hidden, token }) = app.state::<FirstAppearance>().take() else {
        return;
    };
    if launch::first_appearance(is_hidden, has_tray) == Appearance::Shown {
        show(app, &Activation::new(Trigger::Start, token));
    }
}

/// The Dock icon stays hidden through a hidden start, as long as the window.
pub fn before_first_appearance<R: Runtime>(app: &AppHandle<R>, is_hidden: bool) {
    if is_hidden {
        with_main(app, |_| set_dock(app, false));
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
    with_main(&app, |window| set_dock(&app, window.is_visible()?));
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

#[cfg(target_os = "macos")]
fn set_dock<R: Runtime>(app: &AppHandle<R>, is_window_open: bool) -> tauri::Result<()> {
    let is_always_shown = app.state::<Dock>().is_always_shown.load(Ordering::Relaxed);
    app.set_dock_visibility(is_window_open || is_always_shown)
}

#[cfg(not(target_os = "macos"))]
#[allow(clippy::unnecessary_wraps)]
fn set_dock<R: Runtime>(_app: &AppHandle<R>, _is_window_open: bool) -> tauri::Result<()> {
    Ok(())
}
