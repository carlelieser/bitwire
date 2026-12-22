//! The settings window: one at a time, opened by a command or the app menu.

use tauri::{AppHandle, Emitter, Manager, Runtime, WebviewUrl, WebviewWindowBuilder};

/// The front end shows the settings in the window with this label.
pub const LABEL: &str = "settings";

/// Asks an open settings window to show the section with this name.
const SHOW_SECTION: &str = "show-section";

/// The section a name stands for: lowercase letters only, so it is safe in a URL.
pub fn section(name: Option<&str>) -> Option<&str> {
    name.filter(|name| !name.is_empty() && name.bytes().all(|byte| byte.is_ascii_lowercase()))
}

/// The page the window loads, naming the section it opens on.
pub fn page(name: Option<&str>) -> String {
    match section(name) {
        Some(section) => format!("index.html?section={section}"),
        None => "index.html".to_owned(),
    }
}

/// Opens the settings window, or brings the open one forward.
pub fn open<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<()> {
    open_at(app, None)
}

/// Opens the settings window on a section; an open one is told to show it.
pub fn open_at<R: Runtime>(app: &AppHandle<R>, name: Option<&str>) -> tauri::Result<()> {
    if let Some(window) = app.get_webview_window(LABEL) {
        window.unminimize()?;
        if let Some(section) = section(name) {
            app.emit_to(LABEL, SHOW_SECTION, section)?;
        }
        return window.set_focus();
    }
    WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App(page(name).into()))
        .title("Settings")
        .inner_size(760.0, 560.0)
        .min_inner_size(600.0, 400.0)
        .center()
        .build()?;
    Ok(())
}

// Async, because creating a window in a blocking command deadlocks on Windows.
#[tauri::command]
pub async fn open_settings(app: AppHandle, section: Option<String>) -> Result<(), String> {
    open_at(&app, section.as_deref()).map_err(|error| format!("Bitwire can't open the settings: {error}."))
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
