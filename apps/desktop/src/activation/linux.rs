//! On Linux GTK turns a window's startup id into an `xdg-activation` request
//! on Wayland and into startup notification on X11. A second start hands its
//! token to the running instance over the single-instance plugin's own call
//! on the session bus, since the plugin passes on no environment.

use gtk::glib::object::Cast as _;
use gtk::prelude::GtkWindowExt as _;
use tauri::{Manager as _, WebviewWindow};
use zbus::Connection;

use super::report::{Observed, Parent};
use super::start::{from_environment, with_token};

/// The single-instance plugin's interface and method
/// (tauri-plugin-single-instance 2.5, `platform_impl/linux.rs`).
const INTERFACE: &str = "org.SingleInstance.DBus";
const METHOD: &str = "ExecuteCallback";
/// A transient parent that is none of the app's labelled windows.
const OTHER: &str = "other";

pub fn present(window: &WebviewWindow, token: Option<&str>) -> tauri::Result<()> {
    let token = token.map(str::to_owned);
    on_main(window, move |window| {
        let gtk = window.gtk_window()?;
        if let Some(token) = &token {
            gtk.set_startup_id(token);
        }
        gtk.present();
        Ok(())
    })
}

pub fn observe(window: &WebviewWindow) -> Option<Observed> {
    on_main(window, |window| {
        let gtk = window.gtk_window()?;
        let transient_for = match gtk.transient_for() {
            None => Parent::None,
            Some(parent) => Parent::Window(label_of(window, &parent)),
        };
        Ok(Observed {
            urgency_hint: gtk.is_urgency_hint(),
            transient_for,
        })
    })
    .ok()
}

fn label_of(window: &WebviewWindow, parent: &gtk::Window) -> String {
    let is_parent = |open: &WebviewWindow| {
        open.gtk_window()
            .is_ok_and(|gtk| gtk.upcast_ref::<gtk::Window>() == parent)
    };
    window
        .webview_windows()
        .into_iter()
        .find_map(|(label, open)| is_parent(&open).then_some(label))
        .unwrap_or_else(|| OTHER.to_owned())
}

/// Runs `act` on the main thread, where GTK lives, and waits for it; on the
/// main thread itself Tauri runs it at once.
fn on_main<T: Send + 'static>(
    window: &WebviewWindow,
    act: impl FnOnce(&WebviewWindow) -> tauri::Result<T> + Send + 'static,
) -> tauri::Result<T> {
    let target = window.clone();
    let (sender, done) = std::sync::mpsc::channel();
    window.run_on_main_thread(move || drop(sender.send(act(&target))))?;
    done.recv().map_err(|_| tauri::Error::FailedToReceiveMessage)?
}

/// Hands this start's arguments and activation token to the running
/// instance of the app with this identifier. `false` when there is no token
/// or none took them: the plugin's own check follows, without the token.
pub fn hand_over(identifier: &str) -> bool {
    let Some(token) = from_environment(|name| std::env::var(name).ok()) else {
        return false;
    };
    let argv: Vec<String> = std::env::args_os()
        .map(|argument| argument.to_string_lossy().into_owned())
        .collect();
    let argv = with_token(argv, Some(&token));
    // As the plugin sends it; the running instance does not read it.
    let cwd = std::env::current_dir().unwrap_or_default();
    let cwd = cwd.to_string_lossy().into_owned();
    tauri::async_runtime::block_on(call(identifier, argv, cwd)).is_ok()
}

async fn call(identifier: &str, argv: Vec<String>, cwd: String) -> zbus::Result<()> {
    let name = format!("{identifier}.SingleInstance");
    let path = format!("/{}", name.replace('.', "/").replace('-', "_"));
    let session = Connection::session().await?;
    session
        .call_method(
            Some(name.as_str()),
            path.as_str(),
            Some(INTERFACE),
            METHOD,
            &(argv, cwd),
        )
        .await?;
    Ok(())
}
