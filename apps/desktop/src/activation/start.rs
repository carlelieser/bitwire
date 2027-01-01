//! The activation token a start is given, and how a second start passes it to
//! the running one, which has only its arguments (ARCHITECTURE §10.1). Pure, so
//! it is tested on every platform.

use std::fmt;

use super::{Activation, Trigger};
use crate::launch;

/// Carries the token; the running instance takes it out before anything
/// reads the arguments, so it is never logged or taken as a link.
pub const ARGUMENT: &str = "--activation-token=";

/// Wayland's token first, then X11's startup notification id.
pub const VARIABLES: [&str; 2] = ["XDG_ACTIVATION_TOKEN", "DESKTOP_STARTUP_ID"];

const TOKEN_LIMIT: usize = 1024;

#[derive(Clone, PartialEq, Eq)]
pub enum Given {
    None,
    Rejected,
    Token(String),
    /// An in-app request on Linux, whose focus call asks GTK for a token
    /// from the input's serial; there is no token string to hand on.
    Implicit,
}

impl Given {
    pub fn token(&self) -> Option<&str> {
        match self {
            Self::Token(token) => Some(token),
            Self::None | Self::Rejected | Self::Implicit => None,
        }
    }

    pub fn of(text: &str) -> Self {
        if text.is_empty() {
            Self::None
        } else if is_token(text) {
            Self::Token(text.to_owned())
        } else {
            Self::Rejected
        }
    }
}

/// The token stays out of anything printed.
impl fmt::Debug for Given {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::None => "None",
            Self::Rejected => "Rejected",
            Self::Token(_) => "Token(..)",
            Self::Implicit => "Implicit",
        })
    }
}

/// A token is opaque: 1 to 1,024 bytes of UTF-8 with no control character.
/// GNOME puts the launcher entry's name in it, so spaces and non-ASCII letters occur.
fn is_token(text: &str) -> bool {
    (1..=TOKEN_LIMIT).contains(&text.len()) && !text.chars().any(char::is_control)
}

#[derive(Debug, PartialEq, Eq)]
pub struct Taken {
    pub given: Given,
    /// Each variable that is set, empty or not, so nothing started later
    /// (the engine, a browser) inherits a spent token.
    pub to_remove: Vec<&'static str>,
}

pub fn taken(read: impl Fn(&str) -> Option<Vec<u8>>) -> Taken {
    let mut to_remove = Vec::new();
    let mut found = Vec::new();
    for name in VARIABLES {
        if let Some(bytes) = read(name) {
            to_remove.push(name);
            found.push(String::from_utf8(bytes).map_or(Given::Rejected, |text| Given::of(&text)));
        }
    }
    Taken {
        given: first_of(found),
        to_remove,
    }
}

fn first_of(found: impl IntoIterator<Item = Given>) -> Given {
    found
        .into_iter()
        .fold(Given::None, |kept, next| match (kept, next) {
            (token @ Given::Token(_), _) | (_, token @ Given::Token(_)) => token,
            (Given::Rejected, _) | (_, Given::Rejected) => Given::Rejected,
            (Given::None, Given::None) => Given::None,
            (Given::Implicit, _) | (_, Given::Implicit) => Given::None,
        })
}

pub fn with_token(mut argv: Vec<String>, token: Option<&str>) -> Vec<String> {
    argv.extend(token.map(|token| format!("{ARGUMENT}{token}")));
    argv
}

#[derive(Debug, PartialEq, Eq)]
pub struct SecondStart {
    pub activation: Activation,
    pub argv: Vec<String>,
}

/// The last token wins, since the hand-over appends its own after any typed
/// one. `--hidden` asks a running instance for nothing, so it is dropped
/// rather than passed on as a link or file.
pub fn second_start(argv: Vec<String>) -> SecondStart {
    let (tokens, argv): (Vec<String>, Vec<String>) = argv
        .into_iter()
        .partition(|argument| argument.starts_with(ARGUMENT));
    let given = first_of(
        tokens
            .iter()
            .rev()
            .filter_map(|argument| argument.strip_prefix(ARGUMENT))
            .map(Given::of),
    );
    let (_, argv) = launch::take_hidden(argv);
    let activation = Activation::given(Trigger::SecondInstance, given);
    SecondStart { activation, argv }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BusAddress {
    pub name: String,
    pub path: String,
}

/// The single-instance plugin's name and object path for the app with this
/// identifier, as tauri-plugin-single-instance 2.5.5 builds them without its
/// `semver` feature (`platform_impl/linux.rs`).
pub fn bus_address(identifier: &str) -> BusAddress {
    let name = format!("{identifier}.SingleInstance");
    let path = format!("/{}", name.replace('.', "/").replace('-', "_"));
    BusAddress { name, path }
}
