//! A start of the app: how it asks to open, whether the main window first
//! shows (ARCHITECTURE §10.1), and what a second start asks of the running
//! one. Linux and Windows hand the links and files a person opens with
//! Bitwire (**Open with**, a double-click) to it as arguments: they open the
//! add dialog as a drop on the Dock icon does, except that it always opens,
//! since another program chose them (FEATURES F-1.3). A file on another host
//! isn't opened, and the window the person sees says so.

use tauri::{AppHandle, Manager, Runtime, Url};

use crate::activation::{self, Activation, Trigger};
use crate::add::{self, Destination, Offer, Origin, Pending};
use crate::{logged, opened, refusals, window};

/// Starts the app with no window, to the tray, as a login item does: the
/// tree's one spelling of it, the login item's own argument.
pub use bw_integrate::login_item::HIDDEN;

/// Ends the shell's own flags: what follows is never one.
const END_OF_FLAGS: &str = "--";

/// What the main window does when this start first shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Appearance {
    Shown,
    /// Left hidden: the tray icon stands in for it.
    Hidden,
}

/// Takes [`HIDDEN`] out of a start's arguments, given the program first:
/// whether it was there, and every other argument in its order.
///
/// It consumes each argument that is exactly `--hidden`, after the program
/// and before the first `--`, and nothing else. It leaves, unchanged and in
/// order: the program (`argv[0]`), even if it is `--hidden`; the first `--`
/// and everything after it, a `--hidden` there included; and every other
/// argument, `--hidden=1`, `--hiddenx` and other `--flags` included, which
/// the caller decides about.
pub fn take_hidden(argv: Vec<String>) -> (bool, Vec<String>) {
    let mut is_hidden = false;
    let mut is_flag = true;
    let mut kept = Vec::with_capacity(argv.len());
    for (index, argument) in argv.into_iter().enumerate() {
        is_flag = is_flag && argument != END_OF_FLAGS;
        if index > 0 && is_flag && argument == HIDDEN {
            is_hidden = true;
        } else {
            kept.push(argument);
        }
    }
    (is_hidden, kept)
}

/// Whether a start's arguments, the program first, ask for no window.
pub fn is_hidden_start(argv: &[String]) -> bool {
    take_hidden(argv.to_vec()).0
}

/// Whether a first start keeps the window hidden: it asked for none and its
/// arguments give nothing to open, since a link or file shows the window. A
/// file on another host opens nothing: the window takes its name once it is
/// first shown.
pub fn is_hidden_first_start(argv: &[String]) -> bool {
    is_hidden_start(argv) && opened::arguments(argv).is_empty()
}

/// A start shows the window, unless it asked for none and a tray icon can
/// bring the window back: the app never runs with nothing on screen.
pub fn first_appearance(is_hidden: bool, has_tray: bool) -> Appearance {
    if is_hidden && has_tray {
        Appearance::Hidden
    } else {
        Appearance::Shown
    }
}

/// The main window counts as open while it is shown, and while this start's
/// first showing of it is due.
pub fn is_window_open(is_visible: bool, is_showing_due: bool) -> bool {
    is_visible || is_showing_due
}

/// A first start: what its arguments open waits for the main window's add
/// dialog, which takes it as its page starts, and the window first shows.
pub fn on_first_start<R: Runtime>(app: &AppHandle<R>, argv: &[String]) {
    tell_refused(app, opened::refused_names(argv), window::MAIN);
    let read = read(&opened::arguments(argv));
    tell_empty(app, read.empty_lists, window::MAIN);
    tell_elsewhere(app, read.elsewhere_lists, window::MAIN);
    let not_unicode = opened::unreadable_count(argv) + read.not_unicode;
    tell_not_unicode(app, not_unicode, window::MAIN);
    app.state::<Pending>()
        .push(Destination::Sheet, &Offer::by_start(&read.text));
}

/// What a start or a drop asks of the running instance.
struct Opening {
    /// The text its links and files give; `None` when they give none to
    /// open the add dialog with.
    text: Option<String>,
    origin: Origin,
    /// Files on another host.
    refused: Vec<String>,
    /// Lists with no link in them.
    empty: Vec<String>,
    /// Lists whose every link is on another host.
    elsewhere: Vec<String>,
    /// How many files' paths aren't valid text.
    not_unicode: usize,
    activation: Activation,
}

/// The text to open the add dialog with: none when every list given was
/// empty or had only links on another host, or every file's path isn't
/// valid text, which the person is told instead, never given an empty
/// dialog. `told` is how many such things the person is told.
fn offered(text: String, told: usize) -> Option<String> {
    (!text.is_empty() || told == 0).then_some(text)
}

/// A second start of the app brings the main window forward, on the main
/// thread, with the activation token it passed on; with links or files to
/// open, it opens the add dialog with them, which a link always does
/// (`--hidden` included). Files on another host are told in the window that
/// comes forward. Its lists are read where it arrives. A list with no link
/// opens no dialog and is told in the window by its name; with other links
/// given, the dialog opens with them and tells it.
pub fn on_second_start<R: Runtime>(app: &AppHandle<R>, argv: Vec<String>) {
    let start = activation::second_start(argv);
    let urls = opened::arguments(&start.argv);
    let read = (!urls.is_empty()).then(|| read(&urls));
    let not_unicode =
        opened::unreadable_count(&start.argv) + read.as_ref().map_or(0, |read| read.not_unicode);
    let (text, empty, elsewhere) = read.map_or((None, Vec::new(), Vec::new()), |read| {
        let told = read.empty_lists.len() + read.elsewhere_lists.len() + not_unicode;
        (offered(read.text, told), read.empty_lists, read.elsewhere_lists)
    });
    let opening = Opening {
        text,
        origin: Origin::Start,
        refused: opened::refused_names(&start.argv),
        empty,
        elsewhere,
        not_unicode,
        activation: start.activation,
    };
    let target = app.clone();
    if app.run_on_main_thread(move || open(&target, opening)).is_err() {
        logged::said("can't show the main window");
    }
}

/// Links or files dropped on the Dock icon open the add dialog as the
/// person's own drop does; a list with no link opens no dialog and is told
/// in the window brought forward, by its name.
pub fn on_dropped<R: Runtime>(app: &AppHandle<R>, urls: &[Url]) {
    let dropped = opened::dropped(urls, opened::read_list);
    if dropped.network_lines > 0 {
        logged::counted(
            "left out of the dropped files, on another host",
            dropped.network_lines,
        );
    }
    let told = dropped.empty_lists.len() + dropped.elsewhere_lists.len() + dropped.not_unicode;
    let opening = Opening {
        text: offered(dropped.text, told),
        origin: Origin::Person,
        refused: Vec::new(),
        empty: dropped.empty_lists,
        elsewhere: dropped.elsewhere_lists,
        not_unicode: dropped.not_unicode,
        activation: Activation::by(Trigger::Dock),
    };
    open(app, opening);
}

fn open<R: Runtime>(app: &AppHandle<R>, opening: Opening) {
    let Some(text) = opening.text else {
        window::show(app, &opening.activation);
        tell_refused(app, opening.refused, window::MAIN);
        tell_not_unicode(app, opening.not_unicode, window::MAIN);
        tell_empty(app, opening.empty, window::MAIN);
        return tell_elsewhere(app, opening.elsewhere, window::MAIN);
    };
    let dialog = add::window::dialog_label(app);
    let offer = Offer {
        text: &text,
        origin: opening.origin,
    };
    if add::open(app, &offer, &opening.activation).is_err() {
        logged::said("can't open the add dialog");
    }
    tell_refused(app, opening.refused, dialog);
    tell_not_unicode(app, opening.not_unicode, dialog);
    tell_empty(app, opening.empty, dialog);
    tell_elsewhere(app, opening.elsewhere, dialog);
}

fn tell_elsewhere<R: Runtime>(app: &AppHandle<R>, names: Vec<String>, window: &str) {
    if refusals::tell_elsewhere(app, names, window).is_err() {
        logged::said("can't tell a window which lists have only links on another host");
    }
}

fn tell_refused<R: Runtime>(app: &AppHandle<R>, names: Vec<String>, window: &str) {
    if refusals::tell(app, names, window).is_err() {
        logged::said("can't tell a window which files are on another host");
    }
}

fn tell_not_unicode<R: Runtime>(app: &AppHandle<R>, count: usize, window: &str) {
    if refusals::tell_not_unicode(app, count, window).is_err() {
        logged::said("can't tell a window how many files' paths aren't valid text");
    }
}

fn tell_empty<R: Runtime>(app: &AppHandle<R>, names: Vec<String>, window: &str) {
    if refusals::tell_empty(app, names, window).is_err() {
        logged::said("can't tell a window which lists have no links");
    }
}

/// What the arguments give, saying how many were left out, and nothing of
/// what they hold.
fn read(urls: &[Url]) -> opened::StartText {
    let read = opened::start_text(urls, opened::read_list);
    let left_out = read.ignored + read.network_lines;
    if left_out > 0 {
        logged::counted(
            "left out of the start's arguments, past 1 MiB or on another host",
            left_out,
        );
    }
    read
}
