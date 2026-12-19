//! The settings window: one at a time, opened by a command or the app menu.

use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

/// The front end shows the settings in the window with this label.
const LABEL: &str = "settings";

/// Opens the settings window, or brings the open one forward.
pub fn open(app: &AppHandle) -> tauri::Result<()> {
    if let Some(window) = app.get_webview_window(LABEL) {
        window.unminimize()?;
        return window.set_focus();
    }
    WebviewWindowBuilder::new(app, LABEL, WebviewUrl::default())
        .title("Settings")
        .inner_size(760.0, 560.0)
        .min_inner_size(600.0, 400.0)
        .center()
        .build()?;
    Ok(())
}

// Async, because creating a window in a blocking command deadlocks on Windows.
#[tauri::command]
pub async fn open_settings(app: AppHandle) -> Result<(), String> {
    open(&app).map_err(|error| format!("Bitwire can't open the settings: {error}."))
}

/// The standard app menu with **Settings…** where macOS puts it.
#[cfg(target_os = "macos")]
pub fn menu(app: &AppHandle) -> tauri::Result<tauri::menu::Menu<tauri::Wry>> {
    use tauri::menu::{Menu, MenuItem};

    let menu = Menu::default(app)?;
    let settings = MenuItem::with_id(app, LABEL, "Settings…", true, Some("Cmd+,"))?;
    if let Some(submenu) = menu.items()?.first().and_then(|item| item.as_submenu()) {
        // After "About Bitwire" and its separator.
        submenu.insert(&settings, 2)?;
    }
    Ok(menu)
}

#[cfg(target_os = "macos")]
pub fn on_menu(app: &AppHandle, event: &tauri::menu::MenuEvent) {
    if *event.id() == LABEL
        && let Err(error) = open(app)
    {
        eprintln!("bitwire: can't open the settings window: {error}");
    }
}
