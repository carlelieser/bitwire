//! Opening the add dialog: on the main window, or in a window of its own.

use tauri::{AppHandle, Emitter, Manager, Runtime, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use super::ADD_DOWNLOAD;
use super::place::{Display, centered, display_at};
use super::route::{Destination, MainWindow, Offer, Pending, Waiting, destination};
use crate::activation::{Activation, bring_forward};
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

/// The label of the window [`open`] shows the dialog in now: the main
/// window's, or this one's while the main window is hidden, minimized, or
/// gone.
pub fn dialog_label<R: Runtime>(app: &AppHandle<R>) -> &'static str {
    match destination(main_state(app)) {
        Destination::Sheet => main_window::MAIN,
        Destination::Standalone => LABEL,
    }
}

/// Opens the add dialog with the offered text in it, where the main
/// window's state says.
pub fn open<R: Runtime>(app: &AppHandle<R>, offer: &Offer<'_>, activation: &Activation) -> tauri::Result<()> {
    match destination(main_state(app)) {
        Destination::Sheet => open_in_main(app, offer, activation),
        Destination::Standalone => {
            app.state::<Pending>().push(Destination::Standalone, offer);
            open_standalone(app, activation)
        }
    }
}

/// Brings the main window forward and gives the text to its dialog, whatever
/// state the window was in.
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

/// Centers the window on the display under the pointer, else leaves it where
/// the system put it.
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

/// What waits for the dialog in the window that asks.
#[tauri::command]
pub fn take_add_text(app: AppHandle, window: WebviewWindow) -> Waiting {
    let destination = if window.label() == LABEL {
        Destination::Standalone
    } else {
        Destination::Sheet
    };
    app.state::<Pending>().take(destination)
}

/// Closes the standalone window once the dialog is done.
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
