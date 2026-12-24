//! The activation token a second start of the app passes to the running one,
//! which has only its arguments (ARCHITECTURE §10.1).

use super::{Activation, Trigger};

/// Carries the token; the running instance takes it out before anything
/// reads the arguments, so it is never logged or taken as a link.
pub const ARGUMENT: &str = "--activation-token=";

/// Wayland's token first, then X11's startup notification id.
const VARIABLES: [&str; 2] = ["XDG_ACTIVATION_TOKEN", "DESKTOP_STARTUP_ID"];

/// The token the system gave this start, read with `read` (the environment).
pub fn from_environment(read: impl Fn(&str) -> Option<String>) -> Option<String> {
    VARIABLES
        .iter()
        .filter_map(|&name| read(name))
        .find(|token| !token.is_empty())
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
    /// The arguments without the token.
    pub argv: Vec<String>,
}

/// Takes the token out of a second start's arguments.
pub fn second_start(argv: Vec<String>) -> SecondStart {
    let (tokens, argv): (Vec<String>, Vec<String>) = argv
        .into_iter()
        .partition(|argument| argument.starts_with(ARGUMENT));
    let token = tokens
        .iter()
        .filter_map(|argument| argument.strip_prefix(ARGUMENT))
        .rfind(|token| !token.is_empty());
    let activation = Activation::new(Trigger::SecondInstance, token.map(str::to_owned));
    SecondStart { activation, argv }
}
