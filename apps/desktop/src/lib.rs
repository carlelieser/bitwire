//! The Bitwire windows. The shell owns the engine connection; the web views
//! reach the engine only through these commands, never the socket
//! (ARCHITECTURE §10.1).

pub mod activation;
pub mod add;
mod appearance;
pub mod call_failure;
pub mod clipboard;
mod complaint;
pub mod crash_reports;
mod data_folder;
pub mod diagnostics;
mod first_showing;
pub mod job_file;
pub mod launch;
pub mod left_over;
pub mod limit_window;
pub mod link;
pub mod logged;
pub mod login_item;
pub mod notify;
pub mod opened;
pub mod picked;
#[cfg(all(feature = "qa-webdriver", target_os = "macos"))]
pub mod qa_webdriver;
pub mod refusals;
pub mod session;
pub mod settings_file;
pub mod settings_window;
pub mod setup_state;
pub mod shell_settings;
pub mod start_time;
pub mod tray;
pub mod tray_host;
pub mod tray_watch;
pub mod update;
mod web_link;
mod window;
pub use appearance::{FirstAppearance, SHOWING_PATIENCE};
pub use first_showing::{
    before_first_appearance, first_appear, is_first_showing_signal, is_main_open, on_first_load,
    waits_for_first_appearance,
};
pub use launch::{on_dropped, on_first_start, on_second_start};
pub use tray_host::{SystemTrayHost, TrayHost};
pub use tray_watch::TrayWatch;
pub use window::{Dock, on_window_event, run_setup_again, shows_tray, toggle};

use std::path::PathBuf;
use std::sync::Arc;

use tauri::{AppHandle, Manager, RunEvent, Runtime, WebviewWindow};
use tauri_plugin_dialog::DialogExt;

#[tauri::command]
async fn choose_folder(window: WebviewWindow, current: Option<PathBuf>) -> Option<picked::Picked> {
    let mut dialog = window.dialog().file().set_parent(&window);
    if let Some(folder) = current.filter(|folder| folder.is_dir()) {
        dialog = dialog.set_directory(folder);
    }
    let (sender, chosen) = tokio::sync::oneshot::channel();
    dialog.pick_folder(move |folder| drop(sender.send(folder)));
    let folder = chosen.await.ok().flatten()?;
    Some(picked::Picked::of(folder.into_path().ok()?))
}

#[tauri::command]
async fn choose_plugin_package(window: WebviewWindow) -> Option<picked::Picked> {
    let dialog = window
        .dialog()
        .file()
        .set_parent(&window)
        .add_filter("Bitwire plugin", &["bwx"]);
    let (sender, chosen) = tokio::sync::oneshot::channel();
    dialog.pick_file(move |file| drop(sender.send(file)));
    let file = chosen.await.ok().flatten()?;
    Some(picked::Picked::of(file.into_path().ok()?))
}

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
        .manage(setup_state::SetupState::new(std::sync::Arc::new(
            link::TokioClock,
        )))
        .manage(refusals::Refusals::default())
        .manage(tray_watch::TrayWatch::new(std::sync::Arc::new(link::TokioClock)))
        .manage(update::Updates::default())
        .manage(notify::Alerts::new(
            std::sync::Arc::new(link::TokioClock),
            std::sync::Arc::new(notify::desk::System),
        ))
        .manage(clipboard::Watching::default())
}

fn with_commands(builder: tauri::Builder<tauri::Wry>) -> tauri::Builder<tauri::Wry> {
    builder.invoke_handler(tauri::generate_handler![
        session::engine_connect,
        session::engine_restart,
        session::defaults::engine_start_with_default_settings,
        session::restore::engine_restore_backup,
        settings_file::reveal_set_aside_settings,
        left_over::left_over_settings,
        session::engine_call,
        settings_window::open_settings,
        limit_window::close_limit,
        add::window::take_add_text,
        refusals::take_start_refusals,
        refusals::take_start_empty,
        refusals::take_start_elsewhere,
        refusals::take_start_not_unicode,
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
        window::ui_interactive,
        window::show_welcome,
        setup_state::setup_state,
        login_item::system_view,
        login_item::set_launch_at_login,
        login_item::open_login_items,
        tray::plugins::set_tray_plugins,
        update::update_status,
        update::update_check,
        update::update_install,
        data_folder::reveal_data_folder,
        web_link::open_web_link,
        diagnostics::save_diagnostics
    ])
}

/// The engine keeps running after the user quits, unless they asked to stop it.
pub fn run() {
    start_time::mark_start();
    #[cfg(target_os = "linux")]
    #[allow(
        unsafe_code,
        reason = "the start's one change to the environment, before any thread exists"
    )]
    // No other thread is alive yet: this is the first statement of `run`,
    // which main calls first.
    let given = unsafe { activation::take_activation_token() };
    let context = tauri::generate_context!();
    #[cfg(target_os = "linux")]
    if is_handed_over(&context.config().identifier, &given) {
        return;
    }
    // Held until the process ends: `run` never returns (#516).
    #[cfg(target_os = "linux")]
    let _session_bus = outlive_session_bus();
    #[cfg(not(target_os = "linux"))]
    let given = activation::Given::None;
    // A panic on this path, the event loop's, ends the app.
    let _main = bw_crash::fatal_here();
    let builder = builder_for(given);
    #[cfg(target_os = "macos")]
    let builder = builder.menu(settings_window::menu);
    #[cfg(all(feature = "qa-webdriver", target_os = "macos"))]
    let builder = with_qa_webdriver(builder);
    builder
        .build(context)
        .expect("the Bitwire window failed to start")
        .run(on_run_event);
}

/// The arguments are read once, after any hand-over.
fn builder_for(given: activation::Given) -> tauri::Builder<tauri::Wry> {
    let keeping = crash_reports::install();
    let argv = start_arguments();
    with_commands(with_state(tauri::Builder::default().manage(keeping)))
        .manage(FirstAppearance::for_start(
            &argv,
            given,
            Arc::new(link::TokioClock),
        ))
        // First, so a second start ends before it does anything else.
        .plugin(tauri_plugin_single_instance::init(|app, argv, cwd| {
            launch::on_second_start(app, opened::against_folder(argv, &cwd));
        }))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(move |app| start_services(app, &argv))
        .on_window_event(window::on_window_event)
        .on_page_load(on_page_load)
        .on_menu_event(on_menu_event)
}

fn start_services(app: &mut tauri::App, argv: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    launch::on_first_start(app.handle(), argv);
    let built = tray::start(app.handle());
    login_item::refresh_at_start(app.handle());
    update::start(app.handle());
    notify::start(app.handle());
    clipboard::start(app.handle());
    tray::built::follow_host(app.handle(), built, || Arc::new(SystemTrayHost::watch()))
}

fn on_page_load(webview: &tauri::Webview, payload: &tauri::webview::PageLoadPayload<'_>) {
    let app = webview.app_handle();
    tray::plugins::on_page_load(app, webview.label(), payload.event());
    setup_state::on_page_load(app, webview.label(), payload.event());
    if first_showing::is_first_showing_signal(webview.label(), payload.event()) {
        first_showing::on_first_load(app);
    }
}

/// An argument that isn't valid text stands as [`opened::NOT_UNICODE`], as a
/// second start's does, which the single-instance plugin rewrites with U+FFFD.
fn start_arguments() -> Vec<String> {
    std::env::args_os().map(opened::argument_text).collect()
}

/// The logged line is fixed words: the error's own text quotes the argument's value.
#[cfg(all(feature = "qa-webdriver", target_os = "macos"))]
fn with_qa_webdriver<R: Runtime>(builder: tauri::Builder<R>) -> tauri::Builder<R> {
    use qa_webdriver::PortArgumentError;
    qa_webdriver::with_server(builder, std::env::args_os()).unwrap_or_else(|error| {
        let why = match error {
            PortArgumentError::NotAPort { .. } => "--qa-webdriver-port needs a port from 1 to 65535",
            PortArgumentError::Repeated { .. } => "--qa-webdriver-port is given more than once",
        };
        logged::failed("can't start the QA WebDriver server", logged::Why::Said(why));
        std::process::exit(2)
    })
}

/// Hands the start over to a running instance; `true` once one took it.
#[cfg(target_os = "linux")]
fn is_handed_over(identifier: &str, given: &activation::Given) -> bool {
    if let Some(line) = activation::start_line(given) {
        // Before the hand-over: a second start ends in exit(0), which runs
        // no destructors, so a buffered log writer (#260) must flush here.
        logged::said(line);
    }
    activation::hand_over(identifier, given)
}

/// GLib makes the shared session-bus connection with `exit-on-close` set, so
/// a lost bus ends the app silently (#516). GLib holds it weakly: the caller
/// keeps the returned one until the process ends, or GTK would get a new one
/// with the flag set again.
#[cfg(target_os = "linux")]
fn outlive_session_bus() -> Option<gtk::gio::DBusConnection> {
    use gtk::gio;
    match gio::bus_get_sync(gio::BusType::Session, None::<&gio::Cancellable>) {
        Ok(connection) => {
            connection.set_exit_on_close(false);
            Some(connection)
        }
        Err(_) => {
            logged::failed("can't take the session bus", logged::Why::Said("there is none"));
            None
        }
    }
}

fn on_menu_event<R: Runtime>(app: &AppHandle<R>, event: tauri::menu::MenuEvent) {
    let id = event.id().as_ref();
    if !settings_window::on_app_menu(app, id) {
        tray::on_menu(app, id);
    }
}

pub fn on_run_event<R: Runtime>(app: &AppHandle<R>, event: RunEvent) {
    if let RunEvent::Exit = event {
        notify::stop(app);
        bw_crash::end_runs();
    }
    #[cfg(target_os = "macos")]
    on_macos_event(app, &event);
}

#[cfg(target_os = "macos")]
fn on_macos_event<R: Runtime>(app: &AppHandle<R>, event: &RunEvent) {
    match event {
        RunEvent::Reopen { .. } => window::show(app, &activation::Activation::by(activation::Trigger::Dock)),
        RunEvent::Opened { urls } => launch::on_dropped(app, urls),
        _ => {}
    }
}
