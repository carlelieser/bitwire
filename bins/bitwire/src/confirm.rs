//! On a terminal `{question} [y/N]` with No the default; elsewhere the
//! command needs `--yes`.

use crate::console::Console;
use crate::exit;
use crate::failure::Failure;

/// Fails before the engine is asked anything.
pub fn require(console: &Console<'_>, is_yes: bool, action: &str) -> Result<(), Failure> {
    if is_yes || console.can_ask() {
        return Ok(());
    }
    Err(Failure::new(
        exit::USAGE,
        format!("refusing to {action} without --yes"),
    ))
}

pub fn proceed(console: &mut Console<'_>, is_yes: bool, question: &str) -> Result<bool, Failure> {
    if is_yes {
        return Ok(true);
    }
    console.ask(question).map_err(|error| Failure::unwritten(&error))
}
