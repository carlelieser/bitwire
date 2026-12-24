//! The activation token a start of the app is given, and how a second start
//! passes it to the running one, which has only its arguments (ARCHITECTURE
//! §10.1). Pure but for [`ProcessEnvironment`], so it is tested on every
//! platform.

use super::{Activation, Trigger};
use crate::launch::HIDDEN;

/// Carries the token; the running instance takes it out before anything
/// reads the arguments, so it is never logged or taken as a link.
pub const ARGUMENT: &str = "--activation-token=";

/// Wayland's token first, then X11's startup notification id.
pub const VARIABLES: [&str; 2] = ["XDG_ACTIVATION_TOKEN", "DESKTOP_STARTUP_ID"];

/// The longest token taken, in bytes.
const TOKEN_LIMIT: usize = 1024;

/// A token is 1 to 1,024 printable ASCII characters; anything else is none.
fn is_token(text: &str) -> bool {
    (1..=TOKEN_LIMIT).contains(&text.len()) && text.bytes().all(|byte| byte.is_ascii_graphic())
}

/// The token the system gave this start, read with `read`.
pub fn from_environment(read: impl Fn(&str) -> Option<String>) -> Option<String> {
    VARIABLES
        .iter()
        .filter_map(|&name| read(name))
        .find(|token| is_token(token))
}

/// The environment as a start sees it.
pub trait Environment {
    fn var(&self, name: &str) -> Option<String>;
    fn remove(&mut self, name: &str);
}

/// Reads this start's token and removes both variables, so nothing started
/// later (the engine, a browser) inherits a spent token.
pub fn take_token(environment: &mut impl Environment) -> Option<String> {
    let token = from_environment(|name| environment.var(name));
    for name in VARIABLES {
        environment.remove(name);
    }
    token
}

/// The process's own environment. Only `run` makes one, first thing, while
/// the process has a single thread.
pub struct ProcessEnvironment(());

impl ProcessEnvironment {
    pub(crate) fn new() -> Self {
        Self(())
    }
}

impl Environment for ProcessEnvironment {
    fn var(&self, name: &str) -> Option<String> {
        std::env::var(name).ok()
    }

    #[expect(
        unsafe_code,
        reason = "edition 2024 marks removing a variable unsafe, since another thread may read the environment"
    )]
    fn remove(&mut self, name: &str) {
        // SAFETY: a `ProcessEnvironment` exists only at the start of `run`,
        // before Tauri, GTK or Tokio start a thread, so no other thread reads
        // or writes the environment.
        unsafe { std::env::remove_var(name) };
    }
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

/// Takes the token and [`HIDDEN`] out of a second start's arguments.
pub fn second_start(argv: Vec<String>) -> SecondStart {
    let (tokens, argv): (Vec<String>, Vec<String>) = argv
        .into_iter()
        .partition(|argument| argument.starts_with(ARGUMENT));
    let (hidden, argv): (Vec<String>, Vec<String>) =
        argv.into_iter().partition(|argument| argument == HIDDEN);
    let token = tokens
        .iter()
        .filter_map(|argument| argument.strip_prefix(ARGUMENT))
        .rfind(|token| is_token(token));
    let activation = Activation::new(Trigger::SecondInstance, token.map(str::to_owned));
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
