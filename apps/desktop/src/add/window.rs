//! Opening the add dialog: on the main window, or in a window of its own.

use tauri::{AppHandle, Emitter, Manager, Runtime, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use super::ADD_DOWNLOAD;
use super::place::{Display, centered, display_at};
use super::route::{Destination, MainWindow, Offer, Pending, Waiting, destination};
use crate::activation::{Activation, bring_forward};
use crate::appearance::FirstAppearance;
use crate::first_showing::waits_for_first_appearance;
use crate::setup_state::{self, Request};
use crate::window as main_window;

/// The front end shows the add dialog in the window with this label.
pub const LABEL: &str = "add";
const WIDTH: f64 = 640.0;
const HEIGHT: f64 = 640.0;
const MIN_HEIGHT: f64 = 420.0;

fn main_state<R: Runtime>(app: &AppHandle<R>) -> Option<MainWindow> {
    let window = main_window::main(app)?;
    Some(MainWindow {
        is_visible: window.is_visible().ok()?,
        is_minimized: window.is_minimized().ok()?,
    })
}

/// Asks for no window; before the main window first shows, that is the dialog's window too.
pub fn dialog_label<R: Runtime>(app: &AppHandle<R>) -> &'static str {
    let is_first_showing_pending = app
        .try_state::<FirstAppearance>()
        .is_some_and(|first| first.is_pending());
    if is_first_showing_pending {
        return main_window::MAIN;
    }
    match destination(main_state(app)) {
        Destination::Sheet => main_window::MAIN,
        Destination::Standalone => LABEL,
    }
}

/// Before the main window first shows, the dialog waits and opens as its sheet.
pub fn open<R: Runtime>(app: &AppHandle<R>, offer: &Offer<'_>, activation: &Activation) -> tauri::Result<()> {
    if waits_for_first_appearance(app) {
        return wait_for_main(app, offer);
    }
    match destination(main_state(app)) {
        Destination::Sheet => open_in_main(app, offer, activation),
        Destination::Standalone => {
            if wait_for_flow(app, offer, activation) {
                return Ok(());
            }
            app.state::<Pending>().push(Destination::Standalone, offer);
            open_standalone(app, activation)
        }
    }
}

/// While the welcome flow is open, a standalone dialog waits for its end and
/// opens as the main window's sheet. `false` when the flow is not open.
fn wait_for_flow<R: Runtime>(app: &AppHandle<R>, offer: &Offer<'_>, activation: &Activation) -> bool {
    let request = Request::Add {
        text: offer.text.to_owned(),
        origin: offer.origin,
    };
    setup_state::hold(app, request, activation)
}

fn wait_for_main<R: Runtime>(app: &AppHandle<R>, offer: &Offer<'_>) -> tauri::Result<()> {
    let pending = app.state::<Pending>();
    if offer.text.trim().is_empty() {
        pending.ask_for_sheet();
    } else {
        pending.push(Destination::Sheet, offer);
    }
    app.emit_to(main_window::MAIN, ADD_DOWNLOAD, ())
}

pub fn open_in_main<R: Runtime>(
    app: &AppHandle<R>,
    offer: &Offer<'_>,
    activation: &Activation,
) -> tauri::Result<()> {
    app.state::<Pending>().push(Destination::Sheet, offer);
    main_window::show(app, activation);
    app.emit_to(main_window::MAIN, ADD_DOWNLOAD, ())
}

fn open_standalone<R: Runtime>(app: &AppHandle<R>, activation: &Activation) -> tauri::Result<()> {
    if let Some(window) = app.get_webview_window(LABEL) {
        window.unminimize()?;
        bring_forward(&window, activation)?;
        return app.emit_to(LABEL, ADD_DOWNLOAD, ());
    }
    let window = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::default())
        .title("Add downloads")
        .inner_size(WIDTH, HEIGHT)
        .min_inner_size(WIDTH, MIN_HEIGHT)
        .always_on_top(true)
        .disable_drag_drop_handler()
        .visible(false)
        .build()?;
    place(app, &window)?;
    window.show()?;
    bring_forward(&window, activation)
}

fn place<R: Runtime>(app: &AppHandle<R>, window: &WebviewWindow<R>) -> tauri::Result<()> {
    let pointer = app.cursor_position()?;
    let displays: Vec<Display> = window
        .available_monitors()?
        .iter()
        .map(|monitor| Display {
            x: monitor.position().x,
            y: monitor.position().y,
            width: monitor.size().width,
            height: monitor.size().height,
            scale: monitor.scale_factor(),
        })
        .collect();
    match display_at(&displays, pointer.x, pointer.y) {
        Some(display) => {
            let (x, y) = centered(display, WIDTH, HEIGHT);
            window.set_position(tauri::PhysicalPosition::new(x, y))
        }
        None => window.center(),
    }
}

#[tauri::command]
pub fn take_add_text(app: AppHandle, window: WebviewWindow) -> Waiting {
    take_text(&app, window.label())
}

/// The main window is told again of a text-less request made before it first
/// showed, which its page may not have been listening for.
pub fn take_text<R: Runtime>(app: &AppHandle<R>, label: &str) -> Waiting {
    let destination = if label == LABEL {
        Destination::Standalone
    } else {
        Destination::Sheet
    };
    let pending = app.state::<Pending>();
    let waiting = pending.take(destination);
    let is_asked = destination == Destination::Sheet && pending.take_sheet_ask();
    if is_asked && app.emit_to(main_window::MAIN, ADD_DOWNLOAD, ()).is_err() {
        crate::logged::said("can't open the add dialog");
    }
    waiting
}

// Async, because closing a window in a blocking command deadlocks on Windows.
#[tauri::command]
pub async fn close_add(app: AppHandle) -> Result<(), String> {
    match app.get_webview_window(LABEL) {
        Some(window) => window
            .close()
            .map_err(|error| format!("Bitwire can't close the add window: {error}.")),
        None => Ok(()),
    }
}
