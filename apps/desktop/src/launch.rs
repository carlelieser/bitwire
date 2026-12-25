//! How a start of the app asks to open, and whether the main window first
//! shows (ARCHITECTURE §10.1). Pure, so it is tested on every platform.

/// Starts the app with no window, to the tray, as a login item does: the
/// login item's own argument, defined once.
pub use bw_integrate::login_item::HIDDEN;

/// What the main window does when its page has first loaded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Appearance {
    Shown,
    /// Left hidden: the tray icon stands in for it.
    Hidden,
}

/// Whether a start's arguments, the program first, ask for no window.
pub fn is_hidden_start(argv: &[String]) -> bool {
    argv.iter().skip(1).any(|argument| argument == HIDDEN)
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
