//! The main window, which hides instead of closing while the tray icon
//! stands in for it (FEATURES §5 "Tray and menu bar"); its first showing is
//! in [`crate::first_showing`] (ARCHITECTURE §10.1).

use std::sync::atomic::{AtomicBool, Ordering};

use tauri::{AppHandle, Emitter, Manager, Runtime, WebviewWindow, Window, WindowEvent};

use crate::activation::{self, Activation, Trigger};
use crate::appearance::FirstAppearance;
use crate::first_showing::is_main_open;
use crate::notify;
use crate::shell_settings::ShellSettings;
use crate::tray::Tray;
use crate::tray_watch;

pub const MAIN: &str = "main";

/// Asks the main window to run the welcome flow again.
const SHOW_WELCOME: &str = "show-welcome";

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
/// ends this start's own first showing of it. Before the window exists it
/// asks that first showing for the window instead, so a hidden start shows
/// it too.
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

/// Brings the main window forward for the welcome flow run again from
/// Settings → General (FEATURES F-5.1), and tells it so. Raising the window
/// logs its own failure, as every other raise does, and does not fail the
/// request; a missing main window or an event that cannot be sent does.
pub fn run_setup_again<R: Runtime>(app: &AppHandle<R>, activation: &Activation) -> tauri::Result<()> {
    main(app).ok_or(tauri::Error::WindowNotFound)?;
    show(app, activation);
    app.emit_to(MAIN, SHOW_WELCOME, ())
}

/// **Run setup again**, from the settings window.
#[tauri::command]
pub fn show_welcome(app: AppHandle) -> Result<(), String> {
    run_setup_again(&app, &Activation::by(Trigger::Menu)).map_err(|error| error.to_string())
}

/// A second start of the app brings the main window forward, on the main
/// thread, with the activation token it passed on, `--hidden` or not; its
/// other arguments are unused.
pub fn on_second_start<R: Runtime>(app: &AppHandle<R>, argv: Vec<String>) {
    let activation = activation::second_start(argv).activation;
    let target = app.clone();
    if app
        .run_on_main_thread(move || show(&target, &activation))
        .is_err()
    {
        crate::logged::said("can't show the main window");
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
        tray_watch::hidden(app);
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

pub(crate) fn with_main<R: Runtime>(
    app: &AppHandle<R>,
    change: impl FnOnce(&WebviewWindow<R>) -> tauri::Result<()>,
) {
    if let Some(Err(_)) = main(app).map(|window| change(&window)) {
        crate::logged::said("can't change the main window");
    }
}

/// Shows the Dock icon while the main window is open or *Always show in
/// Dock* is on, and hides it otherwise.
pub(crate) fn set_dock<R: Runtime>(app: &AppHandle<R>, is_window_open: bool) -> tauri::Result<()> {
    let dock = app.state::<Dock>();
    let is_shown = is_window_open || dock.is_always_shown.load(Ordering::Relaxed);
    dock.is_shown.store(is_shown, Ordering::Relaxed);
    #[cfg(target_os = "macos")]
    app.set_dock_visibility(is_shown)?;
    Ok(())
}
