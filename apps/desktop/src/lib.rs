//! The Bitwire windows. The shell owns the engine connection; the web views
//! reach the engine only through these commands, never the socket
//! (ARCHITECTURE §10.1).

pub mod link;
mod session;
mod settings_window;

use std::path::PathBuf;

use tauri::WebviewWindow;
use tauri_plugin_dialog::DialogExt;

/// Asks for a folder, starting in `current`; `None` when cancelled.
#[tauri::command]
async fn choose_folder(window: WebviewWindow, current: Option<PathBuf>) -> Option<String> {
    let mut dialog = window.dialog().file().set_parent(&window);
    if let Some(folder) = current.filter(|folder| folder.is_dir()) {
        dialog = dialog.set_directory(folder);
    }
    let (sender, chosen) = tokio::sync::oneshot::channel();
    dialog.pick_folder(move |folder| drop(sender.send(folder)));
    let folder = chosen.await.ok().flatten()?;
    Some(folder.into_path().ok()?.display().to_string())
}

/// Opens the main window and runs until every window closes. The engine
/// keeps running.
pub fn run() {
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(session::Connection::default())
        .invoke_handler(tauri::generate_handler![
            session::engine_connect,
            session::engine_restart,
            session::engine_call,
            settings_window::open_settings,
            choose_folder
        ]);
    #[cfg(target_os = "macos")]
    let builder = builder
        .menu(settings_window::menu)
        .on_menu_event(|app, event| settings_window::on_menu(app, &event));
    builder
        .run(tauri::generate_context!())
        .expect("the Bitwire window failed to start");
}
