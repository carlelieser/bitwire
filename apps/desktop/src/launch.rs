//! A start of the app, and what a second start asks of the running one.

use tauri::{AppHandle, Runtime};

use crate::{activation, window};

/// A second start of the app brings the main window forward, with the
/// activation token it passed on; its other arguments are unused.
pub fn on_second_start<R: Runtime>(app: &AppHandle<R>, argv: Vec<String>) {
    let start = activation::second_start(argv);
    window::show(app, &start.activation);
}
