//! On Linux GTK turns a window's startup id into an `xdg-activation` request
//! on Wayland and into startup notification on X11, and the urgency hint into
//! the window manager's hint on X11 (GTK 3.24's Wayland backend ignores it;
//! mutter announces a refused activation itself). A second start hands its
//! token to the running instance over the single-instance plugin's own call
//! on the session bus.

use async_trait::async_trait;
use gtk::glib::object::Cast as _;
use gtk::prelude::GtkWindowExt;
use tauri::{Manager as _, WebviewWindow};
use zbus::Connection;

use super::ask_anew;
use super::hand_over::{Handed, SessionBus, hand_over_within};
use super::report::{Observed, Parent};
use super::start::Given;
use super::start::{bus_address, with_token};
use crate::link::TokioClock;
use crate::opened;

/// The single-instance plugin's interface and method
/// (tauri-plugin-single-instance 2.5.5, `platform_impl/linux.rs`).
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

/// The focus check and the hint in one step on the main thread.
pub fn ask_for_attention(window: &WebviewWindow) -> tauri::Result<bool> {
    on_main(window, |window| Ok(ask_anew(&window.gtk_window()?)))
}

pub fn stop_asking_for_attention(window: &WebviewWindow) -> tauri::Result<()> {
    on_main(window, |window| {
        window.gtk_window()?.set_urgency_hint(false);
        Ok(())
    })
}

impl super::UrgencyHint for gtk::ApplicationWindow {
    fn is_active(&self) -> bool {
        GtkWindowExt::is_active(self)
    }

    fn set_urgency_hint(&self, is_wanted: bool) {
        GtkWindowExt::set_urgency_hint(self, is_wanted);
    }
}

pub fn observe(window: &WebviewWindow) -> Observed {
    let parent = on_main(window, |window| {
        let gtk = window.gtk_window()?;
        Ok(match gtk.transient_for() {
            None => Parent::None,
            Some(parent) => Parent::Window(label_of(window, &parent)),
        })
    });
    parent.map_or(Observed::Failed, Observed::TransientFor)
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
/// (none given, or one refused) or none took them in time: the plugin's own
/// call follows, without it.
pub fn hand_over(identifier: &str, given: &Given) -> bool {
    let Some(token) = given.token() else {
        return false;
    };
    let argv: Vec<String> = std::env::args_os().map(opened::argument_text).collect();
    let cwd = std::env::current_dir().map_or_else(
        |_| String::new(),
        |cwd| opened::argument_text(cwd.into_os_string()),
    );
    let handed = Handed {
        address: bus_address(identifier),
        argv: with_token(argv, Some(token)),
        cwd,
    };
    tauri::async_runtime::block_on(hand_over_within(&Session, &TokioClock, handed))
}

/// The user's session bus.
struct Session;

#[async_trait]
impl SessionBus for Session {
    async fn execute_callback(&self, handed: Handed) -> Result<(), String> {
        call(handed).await.map_err(|error| error.to_string())
    }
}

async fn call(handed: Handed) -> zbus::Result<()> {
    let session = Connection::session().await?;
    let Handed { address, argv, cwd } = handed;
    session
        .call_method(
            Some(address.name.as_str()),
            address.path.as_str(),
            Some(INTERFACE),
            METHOD,
            &(argv, cwd),
        )
        .await?;
    Ok(())
}
