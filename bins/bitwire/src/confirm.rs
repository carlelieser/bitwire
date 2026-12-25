//! Asking before a command loses downloads or files (FEATURES F-5.2
//! *Conventions*, Confirmations): on a terminal `{question} [y/N]` with No
//! the default; elsewhere the command needs `--yes`.

use crate::console::Console;
use crate::exit;
use crate::failure::Failure;

/// Fails, before the engine is asked anything, when nobody is there to ask
/// and `--yes` was not given.
pub fn require(console: &Console<'_>, is_yes: bool, action: &str) -> Result<(), Failure> {
    if is_yes || console.can_ask() {
        return Ok(());
    }
    Err(Failure::new(
        exit::USAGE,
        format!("refusing to {action} without --yes"),
    ))
}

/// Whether to go on: yes under `--yes`, else what the person answers.
pub fn proceed(console: &mut Console<'_>, is_yes: bool, question: &str) -> Result<bool, Failure> {
    if is_yes {
        return Ok(true);
    }
    console.ask(question).map_err(|error| Failure::unwritten(&error))
}
