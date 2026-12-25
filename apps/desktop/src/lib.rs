//! The Bitwire windows. The shell owns the engine connection; the web views
//! reach the engine only through these commands, never the socket
//! (ARCHITECTURE §10.1).

// The app owns its process: what the window cannot show goes to its stderr.
#![allow(clippy::print_stderr)]

pub mod activation;
pub mod add;
pub mod call_failure;
pub mod clipboard;
mod complaint;
mod data_folder;
pub mod job_file;
pub mod launch;
pub mod left_over;
pub mod limit_window;
pub mod link;
pub mod login_item;
pub mod notify;
pub mod opened;
#[cfg(all(feature = "qa-webdriver", target_os = "macos"))]
pub mod qa_webdriver;
pub mod session;
pub mod settings_file;
pub mod settings_window;
pub mod shell_settings;
pub mod tray;
#[cfg(target_os = "linux")]
mod tray_host;
pub mod update;
mod web_link;
mod window;
pub use window::{Dock, FirstAppearance, first_appear, on_second_start, on_window_event};

use std::path::PathBuf;

use tauri::{AppHandle, Manager, RunEvent, Runtime, WebviewWindow};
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

/// Asks for a plugin package to install (`.bwx`); `None` when cancelled.
#[tauri::command]
async fn choose_plugin_package(window: WebviewWindow) -> Option<String> {
    let dialog = window
        .dialog()
        .file()
        .set_parent(&window)
        .add_filter("Bitwire plugin", &["bwx"]);
    let (sender, chosen) = tokio::sync::oneshot::channel();
    dialog.pick_file(move |file| drop(sender.send(file)));
    let file = chosen.await.ok().flatten()?;
    Some(file.into_path().ok()?.display().to_string())
}

/// The state the commands share.
fn with_state(builder: tauri::Builder<tauri::Wry>) -> tauri::Builder<tauri::Wry> {
    builder
        .manage(session::Connection::new(link::Folders::per_user()))
        .manage(tray::Tray::default())
        .manage(window::Dock::default())
        .manage(activation::Activator::new(
            std::sync::Arc::new(activation::System),
            std::sync::Arc::new(link::TokioClock),
        ))
        .manage(add::Pending::default())
        .manage(update::Updates::default())
        .manage(notify::Alerts::new(
            std::sync::Arc::new(link::TokioClock),
            std::sync::Arc::new(notify::desk::System),
        ))
        .manage(clipboard::Watching::default())
}

/// The commands the web views may call.
fn with_commands(builder: tauri::Builder<tauri::Wry>) -> tauri::Builder<tauri::Wry> {
    builder.invoke_handler(tauri::generate_handler![
        session::engine_connect,
        session::engine_restart,
        session::engine_start_with_default_settings,
        settings_file::reveal_set_aside_settings,
        left_over::left_over_settings,
        session::engine_call,
        settings_window::open_settings,
        limit_window::close_limit,
        add::window::take_add_text,
        add::window::close_add,
        choose_folder,
        choose_plugin_package,
        job_file::open_job_file,
        job_file::reveal_job_file,
        clipboard::clipboard_access,
        notify::notification_permission,
        notify::notify_added,
        notify::take_shown_jobs,
        notify::take_unshown_notices,
        notify::open_notification_settings,
        window::apply_shell_settings,
        window::has_tray,
        window::view_shown,
        login_item::system_view,
        login_item::set_launch_at_login,
        login_item::open_login_items,
        tray::plugins::set_tray_plugins,
        update::update_status,
        update::update_check,
        update::update_install,
        data_folder::reveal_data_folder,
        web_link::open_web_link
    ])
}

/// Opens the main window and runs until the user quits. The engine keeps
/// running unless they asked to stop it.
pub fn run() {
    #[cfg(target_os = "linux")]
    #[allow(
        unsafe_code,
        reason = "the start's one change to the environment, before any thread exists"
    )]
    // No other thread is alive here, so nothing can read or write the
    // environment while it changes. This is the first statement of run,
    // which main calls first. What ran before it, library constructors
    // included, has finished and left no thread running, which the debug
    // assertion on /proc/self/task checks.
    let given = unsafe { activation::take_activation_token() };
    let context = tauri::generate_context!();
    #[cfg(target_os = "linux")]
    if is_handed_over(&context.config().identifier, &given) {
        return;
    }
    #[cfg(target_os = "linux")]
    let token = given.token().map(str::to_owned);
    #[cfg(not(target_os = "linux"))]
    let token = None;
    let is_hidden = is_hidden_start();
    let builder = with_commands(with_state(tauri::Builder::default()))
        .manage(window::FirstAppearance::new(is_hidden, token))
        // First, so a second start ends before it does anything else.
        .plugin(tauri_plugin_single_instance::init(|app, argv, _| {
            window::on_second_start(app, argv);
        }))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(move |app| {
            window::before_first_appearance(app.handle(), is_hidden);
            login_item::refresh_at_start(app.handle());
            update::start(app.handle());
            notify::start(app.handle());
            clipboard::start(app.handle());
            Ok(tray::start(app.handle())?)
        })
        .on_window_event(window::on_window_event)
        .on_page_load(on_page_load)
        .on_menu_event(on_menu_event);
    #[cfg(target_os = "macos")]
    let builder = builder.menu(settings_window::menu);
    #[cfg(all(feature = "qa-webdriver", target_os = "macos"))]
    let builder = qa_webdriver::with_server(builder, std::env::args_os()).unwrap_or_else(|error| {
        eprintln!("bitwire: {error}");
        std::process::exit(2)
    });
    builder
        .build(context)
        .expect("the Bitwire window failed to start")
        .run(on_run_event);
}

/// The main window first shows once its page has loaded, when the desktop's
/// tray is known.
fn on_page_load(webview: &tauri::Webview, payload: &tauri::webview::PageLoadPayload<'_>) {
    let app = webview.app_handle().clone();
    tray::plugins::on_page_load(&app, webview.label(), payload.event());
    let is_main_loaded =
        webview.label() == window::MAIN && matches!(payload.event(), tauri::webview::PageLoadEvent::Finished);
    if is_main_loaded {
        tauri::async_runtime::spawn(async move { window::first_appear(&app, window::has_tray().await) });
    }
}

/// Whether this start asked for no window.
fn is_hidden_start() -> bool {
    let argv: Vec<String> = std::env::args_os()
        .map(|argument| argument.to_string_lossy().into_owned())
        .collect();
    launch::is_hidden_start(&argv)
}

/// Writes this start's line when it refused its token, then hands the start
/// over to a running instance if there is one.
/// It acts, though named as a question: `true` once a running instance took the start.
#[cfg(target_os = "linux")]
fn is_handed_over(identifier: &str, given: &activation::Given) -> bool {
    if let Some(line) = activation::start_line(given) {
        // Before the hand-over: a second start ends in the single-instance
        // plugin's exit(0), which runs no destructors. stderr is unbuffered,
        // so the line is out; a buffered log writer (#260) must flush here.
        eprintln!("bitwire: {line}");
    }
    activation::hand_over(identifier, given)
}

/// The app menu's Settings… item, else the tray menu's items.
fn on_menu_event<R: Runtime>(app: &AppHandle<R>, event: tauri::menu::MenuEvent) {
    let id = event.id().as_ref();
    if !settings_window::on_app_menu(app, id) {
        tray::on_menu(app, id);
    }
}

/// What the shell does as the run goes: on quitting, removes the
/// notifications no later run can answer.
pub fn on_run_event<R: Runtime>(app: &AppHandle<R>, event: RunEvent) {
    if let RunEvent::Exit = event {
        notify::stop(app);
    }
    #[cfg(target_os = "macos")]
    on_macos_event(app, &event);
}

/// A click on the Dock icon while the window is hidden, and links or files
/// dropped on it.
#[cfg(target_os = "macos")]
fn on_macos_event<R: Runtime>(app: &AppHandle<R>, event: &RunEvent) {
    match event {
        RunEvent::Reopen { .. } => window::show(app, &activation::Activation::by(activation::Trigger::Dock)),
        RunEvent::Opened { urls } => {
            let dropped = opened::text(urls, opened::read_list);
            if let Err(error) = add::open(app, &dropped, activation::Trigger::Dock) {
                eprintln!("bitwire: can't open the add dialog: {error}");
            }
        }
        _ => {}
    }
}
