//! The main window, which hides instead of closing while the tray icon stands
//! in for it. Its first showing is in [`crate::first_showing`].

use std::sync::atomic::{AtomicBool, Ordering};

use tauri::{AppHandle, Emitter, Manager, Runtime, WebviewWindow, Window, WindowEvent};

use crate::activation::{self, Activation, Trigger};
use crate::appearance::FirstAppearance;
use crate::first_showing::is_main_open;
use crate::notify;
use crate::shell_settings::ShellSettings;
use crate::tray::Tray;
use crate::tray::built::NoTrayIcon;
use crate::tray_watch;

pub const MAIN: &str = "main";

const SHOW_WELCOME: &str = "show-welcome";

pub struct Dock {
    is_always_shown: AtomicBool,
    /// macOS alone has a Dock icon.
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

pub fn is_main_attended<R: Runtime>(app: &AppHandle<R>) -> bool {
    main(app).is_some_and(|window| {
        let is_shown = window.is_visible().unwrap_or(false) && !window.is_minimized().unwrap_or(true);
        is_shown && window.is_focused().unwrap_or(false)
    })
}

/// Whatever shows the window first ends the start's first showing.
pub fn show<R: Runtime>(app: &AppHandle<R>, activation: &Activation) {
    let first = app.try_state::<FirstAppearance>();
    if main(app).is_none() {
        if let Some(first) = first {
            let _ = first.ask_for_window();
        }
        return;
    }
    with_main(app, |window| {
        if let Some(first) = first {
            drop(first.take());
        }
        tray_watch::shown(app);
        set_dock(app, true)?;
        window.unminimize()?;
        window.show()?;
        activation::bring_forward(window, activation)
    });
}

pub fn run_setup_again<R: Runtime>(app: &AppHandle<R>, activation: &Activation) -> tauri::Result<()> {
    main(app).ok_or(tauri::Error::WindowNotFound)?;
    show(app, activation);
    app.emit_to(MAIN, SHOW_WELCOME, ())
}

#[tauri::command]
pub fn show_welcome(app: AppHandle) -> Result<(), String> {
    run_setup_again(&app, &Activation::by(Trigger::Menu)).map_err(|error| error.to_string())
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
        tray_watch::hidden(app);
        set_dock(app, false)
    });
}

/// Closing the main window hides it, or minimizes it where no tray icon could bring it back.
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
                if shows_tray(&app).await {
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
    activation::on_focused(&window);
}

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

#[tauri::command]
pub fn view_shown(app: AppHandle, key: String) {
    app.state::<Tray>().set_shown_view(key);
}

#[tauri::command]
pub fn ui_interactive() {
    if let Some(elapsed_ms) = crate::start_time::elapsed_ms() {
        crate::logged::interactive(elapsed_ms);
    }
}

#[tauri::command]
pub async fn has_tray(app: AppHandle) -> bool {
    shows_tray(&app).await
}

pub async fn shows_tray<R: Runtime>(app: &AppHandle<R>) -> bool {
    app.try_state::<NoTrayIcon>().is_none() && desktop_has_tray().await
}

async fn desktop_has_tray() -> bool {
    #[cfg(target_os = "linux")]
    return crate::tray_host::is_present().await;
    #[cfg(not(target_os = "linux"))]
    true
}

pub(crate) fn with_main<R: Runtime>(
    app: &AppHandle<R>,
    change: impl FnOnce(&WebviewWindow<R>) -> tauri::Result<()>,
) {
    if let Some(Err(_)) = main(app).map(|window| change(&window)) {
        crate::logged::said("can't change the main window");
    }
}

pub(crate) fn set_dock<R: Runtime>(app: &AppHandle<R>, is_window_open: bool) -> tauri::Result<()> {
    let dock = app.state::<Dock>();
    let is_shown = is_window_open || dock.is_always_shown.load(Ordering::Relaxed);
    dock.is_shown.store(is_shown, Ordering::Relaxed);
    #[cfg(target_os = "macos")]
    app.set_dock_visibility(is_shown)?;
    Ok(())
}
