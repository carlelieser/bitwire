//! A start of the app, and what a second start asks of the running one.
//! Linux and Windows hand the links and files a person opens with Bitwire
//! (**Open with**, a double-click) to it as arguments: they open the add
//! dialog as a drop on the Dock icon does, except that it always opens,
//! since another program chose them (FEATURES F-1.3). A file on another host
//! isn't opened, and the window the person sees says so.

use tauri::{AppHandle, Manager, Runtime, Url};

use crate::add::{self, Destination, Offer, Pending};
use crate::{activation, logged, opened, refusals, window};

/// A first start: what its arguments open waits for the main window's add
/// dialog, which takes it as its page starts. The window shows by itself.
pub fn on_first_start<R: Runtime>(app: &AppHandle<R>, argv: &[String]) {
    tell_refused(app, argv, window::MAIN);
    let text = read(&opened::arguments(argv));
    app.state::<Pending>()
        .push(Destination::Sheet, &Offer::by_start(&text));
}

/// A second start of the app brings the main window forward, with the
/// activation token it passed on; with links or files to open, it opens the
/// add dialog with them, which a link always does (`--hidden` included).
/// Files on another host are told in the window that comes forward.
pub fn on_second_start<R: Runtime>(app: &AppHandle<R>, argv: Vec<String>) {
    let start = activation::second_start(argv);
    let urls = opened::arguments(&start.argv);
    if urls.is_empty() {
        window::show(app, &start.activation);
        return tell_refused(app, &start.argv, window::MAIN);
    }
    let dialog = add::window::dialog_label(app);
    let text = read(&urls);
    if add::open(app, &Offer::by_start(&text), &start.activation).is_err() {
        logged::said("can't open the add dialog");
    }
    tell_refused(app, &start.argv, dialog);
}

fn tell_refused<R: Runtime>(app: &AppHandle<R>, argv: &[String], window: &str) {
    if refusals::tell(app, opened::refused_names(argv), window).is_err() {
        logged::said("can't tell a window which files are on another host");
    }
}

/// The text the arguments give, saying how many were left out, and nothing
/// of what they hold.
fn read(urls: &[Url]) -> String {
    let read = opened::start_text(urls, opened::read_list);
    let left_out = read.ignored + read.network_lines;
    if left_out > 0 {
        logged::counted(
            "left out of the start's arguments, past 1 MiB or on another host",
            left_out,
        );
    }
    read.text
}
