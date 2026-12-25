//! The activation token a start of the app is given, and how a second start
//! passes it to the running one, which has only its arguments (ARCHITECTURE
//! §10.1). Pure, so it is tested on every platform; the environment itself
//! is changed only on Linux, at the start of `run`.

use std::fmt;

use super::{Activation, Trigger};
use crate::launch::HIDDEN;

/// Carries the token; the running instance takes it out before anything
/// reads the arguments, so it is never logged or taken as a link.
pub const ARGUMENT: &str = "--activation-token=";

/// Wayland's token first, then X11's startup notification id.
pub const VARIABLES: [&str; 2] = ["XDG_ACTIVATION_TOKEN", "DESKTOP_STARTUP_ID"];

/// The longest token taken, in bytes.
const TOKEN_LIMIT: usize = 1024;

/// The token a start was given, as the raise line reports it.
#[derive(Clone, PartialEq, Eq)]
pub enum Given {
    /// None, or an empty one.
    None,
    /// One that is not a token.
    Rejected,
    Token(String),
}

impl Given {
    pub fn token(&self) -> Option<&str> {
        match self {
            Self::Token(token) => Some(token),
            Self::None | Self::Rejected => None,
        }
    }

    /// From what was given: an empty value is none.
    fn of(text: &str) -> Self {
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
        })
    }
}

/// A token is opaque: 1 to 1,024 bytes of UTF-8 with no control character
/// (A-114). The launcher entry's name GNOME puts in it may hold spaces and
/// letters outside ASCII.
fn is_token(text: &str) -> bool {
    (1..=TOKEN_LIMIT).contains(&text.len()) && !text.chars().any(char::is_control)
}

/// What a start takes from its environment.
#[derive(Debug, PartialEq, Eq)]
pub struct Taken {
    pub given: Given,
    /// Each variable that is set, empty or not, so nothing started later
    /// (the engine, a browser) inherits a spent token.
    pub to_remove: Vec<&'static str>,
}

/// What to read and remove, with `read` looking a variable up as bytes.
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

/// The first token, else rejected if one was, else none.
fn first_of(found: impl IntoIterator<Item = Given>) -> Given {
    found
        .into_iter()
        .fold(Given::None, |kept, next| match (kept, next) {
            (token @ Given::Token(_), _) | (_, token @ Given::Token(_)) => token,
            (Given::Rejected, _) | (_, Given::Rejected) => Given::Rejected,
            (Given::None, Given::None) => Given::None,
        })
}

/// The arguments a second start passes on, with its token.
pub fn with_token(mut argv: Vec<String>, token: Option<&str>) -> Vec<String> {
    argv.extend(token.map(|token| format!("{ARGUMENT}{token}")));
    argv
}

/// What the running instance takes from a second start's arguments.
#[derive(Debug, PartialEq, Eq)]
pub struct SecondStart {
    pub activation: Activation,
    /// Whether it asked for no window ([`HIDDEN`]).
    pub is_hidden: bool,
    /// The arguments without the token and [`HIDDEN`], in their order.
    pub argv: Vec<String>,
}

/// Takes the token and [`HIDDEN`] out of a second start's arguments: every
/// argument that starts with [`ARGUMENT`] goes, and the last token among
/// them is taken, since the hand-over appends its own after any typed one.
pub fn second_start(argv: Vec<String>) -> SecondStart {
    let (tokens, argv): (Vec<String>, Vec<String>) = argv
        .into_iter()
        .partition(|argument| argument.starts_with(ARGUMENT));
    let (hidden, argv): (Vec<String>, Vec<String>) =
        argv.into_iter().partition(|argument| argument == HIDDEN);
    let given = first_of(
        tokens
            .iter()
            .rev()
            .filter_map(|argument| argument.strip_prefix(ARGUMENT))
            .map(Given::of),
    );
    let activation = Activation::given(Trigger::SecondInstance, given);
    SecondStart {
        activation,
        is_hidden: !hidden.is_empty(),
        argv,
    }
}

/// Where on the session bus the running instance listens.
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
