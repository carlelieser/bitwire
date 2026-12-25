//! A start of the app: whether the main window first shows (ARCHITECTURE
//! §10.1) and what a second start asks of the running one. Links and files
//! opened with Bitwire arrive as arguments and always open the add dialog,
//! since another program chose them. Files on another host are refused and
//! the window says so.

use tauri::{AppHandle, Manager, Runtime, Url};

use crate::activation::{self, Activation, Trigger};
use crate::add::{self, Destination, Offer, Origin, Pending};
use crate::{logged, opened, refusals, window};

pub use bw_integrate::login_item::HIDDEN;

const END_OF_FLAGS: &str = "--";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Appearance {
    Shown,
    Hidden,
}

/// Consumes only an exact `--hidden` after the program and before the first
/// `--`; everything else, `--hidden=1` and `--hiddenx` included, is kept.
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

pub fn is_hidden_start(argv: &[String]) -> bool {
    take_hidden(argv.to_vec()).0
}

pub fn is_hidden_first_start(argv: &[String]) -> bool {
    is_hidden_start(argv) && opened::arguments(argv).is_empty()
}

/// Without a tray icon to bring the window back, the app never runs with nothing on screen.
pub fn first_appearance(is_hidden: bool, has_tray: bool) -> Appearance {
    if is_hidden && has_tray {
        Appearance::Hidden
    } else {
        Appearance::Shown
    }
}

pub fn is_window_open(is_visible: bool, is_showing_due: bool) -> bool {
    is_visible || is_showing_due
}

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

struct Opening {
    text: Option<String>,
    origin: Origin,
    refused: Vec<String>,
    empty: Vec<String>,
    elsewhere: Vec<String>,
    not_unicode: usize,
    activation: Activation,
}

/// Never opens an empty dialog when the person is told something instead.
fn offered(text: String, told: usize) -> Option<String> {
    (!text.is_empty() || told == 0).then_some(text)
}

/// A link always opens the add dialog, `--hidden` included.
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

pub fn on_dropped<R: Runtime>(app: &AppHandle<R>, urls: &[Url]) {
    let dropped = opened::dropped(urls, opened::read_list);
    if dropped.network_lines > 0 {
        logged::left_out_links("a dropped list", dropped.network_lines);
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

fn read(urls: &[Url]) -> opened::StartText {
    let read = opened::start_text(urls, opened::read_list);
    if read.ignored > 0 {
        logged::counted("left out of the start's arguments, past 1 MiB", read.ignored);
    }
    if read.network_lines > 0 {
        logged::left_out_links("an opened list", read.network_lines);
    }
    read
}
