//! The main window, which hides instead of closing while the tray icon
//! stands in for it (FEATURES §5 "Tray and menu bar").

use std::sync::atomic::{AtomicBool, Ordering};

use serde::Deserialize;
use tauri::{AppHandle, Manager, WebviewWindow, Window, WindowEvent};

use crate::notify::Alerts;
use crate::notify::content::Switches;
use crate::tray::Tray;

pub const MAIN: &str = "main";

/// *Always show in Dock*; off means only while the main window is open.
#[derive(Default)]
pub struct Dock {
    is_always_shown: AtomicBool,
}

pub fn main(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window(MAIN)
}

pub fn is_main_focused(app: &AppHandle) -> bool {
    main(app).is_some_and(|window| window.is_focused().unwrap_or(false))
}

/// Whether the person is looking at the main window: shown, not minimized, and focused.
pub fn is_main_attended(app: &AppHandle) -> bool {
    main(app).is_some_and(|window| {
        let is_shown = window.is_visible().unwrap_or(false) && !window.is_minimized().unwrap_or(true);
        is_shown && window.is_focused().unwrap_or(false)
    })
}

/// Opens the main window, or brings it forward.
pub fn show(app: &AppHandle) {
    with_main(app, |window| {
        set_dock(app, true)?;
        window.unminimize()?;
        window.show()?;
        window.set_focus()
    });
}

pub fn toggle(app: &AppHandle) {
    let is_open = main(app).is_some_and(|window| {
        window.is_visible().unwrap_or(false) && !window.is_minimized().unwrap_or(false)
    });
    if is_open { hide(app) } else { show(app) }
}

fn hide(app: &AppHandle) {
    with_main(app, |window| {
        window.hide()?;
        set_dock(app, false)
    });
}

/// Keeps the window when the user closes it: hidden, or minimized where no
/// tray icon could bring it back.
pub fn on_event(window: &Window, event: &WindowEvent) {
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

/// Client settings that only the shell can apply.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShellSettings {
    /// The speed beside the menu bar icon; macOS only.
    show_speed: bool,
    /// macOS only.
    always_in_dock: bool,
    #[serde(flatten)]
    notifications: Switches,
}

/// Every window applies the client settings it loads or changes.
#[tauri::command]
pub fn apply_shell_settings(app: AppHandle, settings: ShellSettings) {
    app.state::<Tray>().show_speed(settings.show_speed);
    app.state::<Dock>()
        .is_always_shown
        .store(settings.always_in_dock, Ordering::Relaxed);
    app.state::<Alerts>().set_switches(settings.notifications);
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

fn with_main(app: &AppHandle, change: impl FnOnce(&WebviewWindow) -> tauri::Result<()>) {
    if let Some(Err(error)) = main(app).map(|window| change(&window)) {
        eprintln!("bitwire: can't change the main window: {error}");
    }
}

#[cfg(target_os = "macos")]
fn set_dock(app: &AppHandle, is_window_open: bool) -> tauri::Result<()> {
    let is_always_shown = app.state::<Dock>().is_always_shown.load(Ordering::Relaxed);
    app.set_dock_visibility(is_window_open || is_always_shown)
}

#[cfg(not(target_os = "macos"))]
#[allow(clippy::unnecessary_wraps)]
fn set_dock(_app: &AppHandle, _is_window_open: bool) -> tauri::Result<()> {
    Ok(())
}
