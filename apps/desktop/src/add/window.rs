//! Opening the add dialog: on the main window, or in a window of its own.

use tauri::{AppHandle, Emitter, Manager, Runtime, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use super::ADD_DOWNLOAD;
use super::place::{Display, centered, display_at};
use super::route::{Destination, MainWindow, Pending, destination};
use crate::activation::{Activation, Trigger, bring_forward};
use crate::first_showing::waits_for_first_appearance;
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

/// Opens the add dialog with `text` in it, where the main window's state
/// says. Before the main window first shows, the dialog waits for it and
/// opens as its sheet, with no text too.
pub fn open<R: Runtime>(app: &AppHandle<R>, text: &str, trigger: Trigger) -> tauri::Result<()> {
    if waits_for_first_appearance(app) {
        let pending = app.state::<Pending>();
        if text.trim().is_empty() {
            pending.ask_for_sheet();
        } else {
            pending.push(Destination::Sheet, text);
        }
        return app.emit_to(main_window::MAIN, ADD_DOWNLOAD, ());
    }
    match destination(main_state(app)) {
        Destination::Sheet => open_in_main(app, text, trigger),
        Destination::Standalone => {
            app.state::<Pending>().push(Destination::Standalone, text);
            open_standalone(app, trigger)
        }
    }
}

/// Brings the main window forward and gives the text to its dialog, whatever
/// state the window was in.
pub fn open_in_main<R: Runtime>(app: &AppHandle<R>, text: &str, trigger: Trigger) -> tauri::Result<()> {
    app.state::<Pending>().push(Destination::Sheet, text);
    main_window::show(app, &Activation::by(trigger));
    app.emit_to(main_window::MAIN, ADD_DOWNLOAD, ())
}

fn open_standalone<R: Runtime>(app: &AppHandle<R>, trigger: Trigger) -> tauri::Result<()> {
    if let Some(window) = app.get_webview_window(LABEL) {
        window.unminimize()?;
        bring_forward(&window, &Activation::by(trigger))?;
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
    window.set_focus()
}

/// Centers the window on the display under the pointer, else leaves it where
/// the system put it.
fn place<R: Runtime>(app: &AppHandle<R>, window: &WebviewWindow<R>) -> tauri::Result<()> {
    let pointer = app.cursor_position()?;
    let displays: Vec<Display> = app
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
pub fn take_add_text(app: AppHandle, window: WebviewWindow) -> String {
    take_text(&app, window.label())
}

/// What waits for the dialog in the window labelled `label`. The main
/// window, which takes its text as its page starts, is told again of a
/// request with no text made before it first showed, which the page may
/// not have been listening for.
pub fn take_text<R: Runtime>(app: &AppHandle<R>, label: &str) -> String {
    let destination = if label == LABEL {
        Destination::Standalone
    } else {
        Destination::Sheet
    };
    let pending = app.state::<Pending>();
    let text = pending.take(destination);
    let is_asked = destination == Destination::Sheet && pending.take_sheet_ask();
    if is_asked && let Err(error) = app.emit_to(main_window::MAIN, ADD_DOWNLOAD, ()) {
        eprintln!("bitwire: can't open the add dialog: {error}");
    }
    text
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
