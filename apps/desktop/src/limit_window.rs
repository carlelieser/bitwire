//! The **Custom…** window of the tray's **Speed limit** submenu (FEATURES §5
//! "Tray and menu bar"): one at a time, small, in front.

use tauri::{AppHandle, Manager, Runtime, WebviewUrl, WebviewWindowBuilder};

/// The front end shows the speed limit form in the window with this label.
pub const LABEL: &str = "limit";
const WIDTH: f64 = 360.0;
const HEIGHT: f64 = 230.0;

/// Opens the window, or brings the open one forward.
pub fn open<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<()> {
    if let Some(window) = app.get_webview_window(LABEL) {
        window.unminimize()?;
        return window.set_focus();
    }
    WebviewWindowBuilder::new(app, LABEL, WebviewUrl::default())
        .title("Speed limit")
        .inner_size(WIDTH, HEIGHT)
        .resizable(false)
        .minimizable(false)
        .maximizable(false)
        .always_on_top(true)
        .center()
        .build()?;
    Ok(())
}

/// Closes the window once the limit is set or the person gives up.
// Async, because closing a window in a blocking command deadlocks on Windows.
#[tauri::command]
pub async fn close_limit(app: AppHandle) -> Result<(), String> {
    match app.get_webview_window(LABEL) {
        Some(window) => window
            .close()
            .map_err(|error| format!("Bitwire can't close the speed limit window: {error}.")),
        None => Ok(()),
    }
}
