//! The settings window: one at a time, opened by a command or the app menu.

use tauri::{AppHandle, Emitter, Manager, Runtime, WebviewUrl, WebviewWindowBuilder};

use crate::activation::{self, Activation, Trigger};
use crate::setup_state::{self, Request};

pub const LABEL: &str = "settings";

const SHOW_SECTION: &str = "show-section";

/// Lowercase letters only, so the name is safe in a URL.
pub fn section(name: Option<&str>) -> Option<&str> {
    name.filter(|name| !name.is_empty() && name.bytes().all(|byte| byte.is_ascii_lowercase()))
}

pub fn page(name: Option<&str>) -> String {
    match section(name) {
        Some(section) => format!("index.html?section={section}"),
        None => "index.html".to_owned(),
    }
}

pub fn open<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<()> {
    open_at(app, None, &Activation::by(Trigger::Tray))
}

pub const APP_MENU_ITEM: &str = "app-settings";

/// `false` for any item but the settings one.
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

// Synchronous, so an already-open window is focused while the key or click
// is still being handled and GTK sees that input's serial; creating a window
// in a blocking command deadlocks on Windows, so a first open is spawned.
#[tauri::command]
pub fn open_settings(app: AppHandle, section: Option<String>, trigger: InAppTrigger) -> Result<(), String> {
    if app.get_webview_window(LABEL).is_none() {
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            if open_at(&app, section.as_deref(), &Activation::by(trigger.into())).is_err() {
                crate::logged::said("can't open the settings");
            }
        });
        return Ok(());
    }
    open_at(&app, section.as_deref(), &Activation::by(trigger.into()))
        .map_err(|error| format!("Bitwire can't open the settings: {error}."))
}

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
