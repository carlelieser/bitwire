//! A start of the app, and what a second start asks of the running one.
//! Linux and Windows hand the links and files a person opens with Bitwire
//! (**Open with**, a double-click) to it as arguments: they open the add
//! dialog as a drop on the Dock icon does, which the person confirms
//! (FEATURES F-1.3).

use tauri::{AppHandle, Manager, Runtime};

use crate::add::{self, Destination, Pending};
use crate::{activation, opened, window};

/// A first start: what its arguments open waits for the main window's add
/// dialog, which takes it as its page starts. The window shows by itself.
pub fn on_first_start<R: Runtime>(app: &AppHandle<R>, argv: &[String]) {
    let text = opened::text(&opened::arguments(argv), opened::read_list);
    app.state::<Pending>().push(Destination::Sheet, &text);
}

/// A second start of the app brings the main window forward, with the
/// activation token it passed on; with links or files to open, it opens the
/// add dialog with them.
pub fn on_second_start<R: Runtime>(app: &AppHandle<R>, argv: Vec<String>) {
    let start = activation::second_start(argv);
    let urls = opened::arguments(&start.argv);
    if urls.is_empty() {
        return window::show(app, &start.activation);
    }
    let text = opened::text(&urls, opened::read_list);
    if let Err(error) = add::open(app, &text, &start.activation) {
        eprintln!("bitwire: can't open the add dialog: {error}");
    }
}
