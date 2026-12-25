//! How a start of the app asks to open, and whether the main window first
//! shows (ARCHITECTURE §10.1). Pure, so it is tested on every platform.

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
