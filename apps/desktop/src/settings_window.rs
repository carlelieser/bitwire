//! The settings window: one at a time, opened by a command or the app menu.

use tauri::{AppHandle, Emitter, Manager, Runtime, WebviewUrl, WebviewWindowBuilder};

use crate::activation::{self, Activation, Trigger};
use crate::setup_state::{self, Request};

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

/// Opens the settings window, or brings the open one forward, from the tray.
pub fn open<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<()> {
    open_at(app, None, &Activation::by(Trigger::Tray))
}

/// The macOS app menu's Settings… item, apart from the tray's.
pub const APP_MENU_ITEM: &str = "app-settings";

/// Opens the settings from the app menu when `id` is its item; `false` for
/// any other item.
pub fn on_app_menu<R: Runtime>(app: &AppHandle<R>, id: &str) -> bool {
    if id != APP_MENU_ITEM {
        return false;
    }
    let activation = Activation::by(Trigger::Menu);
    if setup_state::hold(app, Request::Settings, &activation) {
        return true;
    }
    if let Err(error) = open_at(app, None, &activation) {
        let cause = format!("Bitwire can't open the settings: {error}.");
        crate::complaint::show(app, &cause, Trigger::Menu);
    }
    true
}

/// Opens the settings window on a section; an open one is told to show it.
pub fn open_at<R: Runtime>(
    app: &AppHandle<R>,
    name: Option<&str>,
    activation: &Activation,
) -> tauri::Result<()> {
    if let Some(window) = app.get_webview_window(LABEL) {
        window.unminimize()?;
        if let Some(section) = section(name) {
            app.emit_to(LABEL, SHOW_SECTION, section)?;
        }
        return activation::bring_forward(&window, activation);
    }
    WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App(page(name).into()))
        .title("Settings")
        .inner_size(760.0, 560.0)
        .min_inner_size(600.0, 400.0)
        .center()
        .build()?;
    Ok(())
}

/// What in a window asked for the settings.
#[derive(Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InAppTrigger {
    Menu,
    Shortcut,
}

impl From<InAppTrigger> for Trigger {
    fn from(trigger: InAppTrigger) -> Self {
        match trigger {
            InAppTrigger::Menu => Self::Menu,
            InAppTrigger::Shortcut => Self::Shortcut,
        }
    }
}

// Async, because creating a window in a blocking command deadlocks on Windows.
#[tauri::command]
pub async fn open_settings(
    app: AppHandle,
    section: Option<String>,
    trigger: InAppTrigger,
) -> Result<(), String> {
    open_at(&app, section.as_deref(), &Activation::by(trigger.into()))
        .map_err(|error| format!("Bitwire can't open the settings: {error}."))
}

/// The standard app menu with **Settings…** where macOS puts it.
#[cfg(target_os = "macos")]
pub fn menu(app: &AppHandle) -> tauri::Result<tauri::menu::Menu<tauri::Wry>> {
    use tauri::menu::{Menu, MenuItem};

    let menu = Menu::default(app)?;
    let settings = MenuItem::with_id(app, APP_MENU_ITEM, "Settings…", true, Some("Cmd+,"))?;
    if let Some(submenu) = menu.items()?.first().and_then(|item| item.as_submenu()) {
        // After "About Bitwire" and its separator.
        submenu.insert(&settings, 2)?;
    }
    Ok(menu)
}
