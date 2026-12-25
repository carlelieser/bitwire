//! An input refused before any protocol takes it: one no adapter takes,
//! or a link to an unspecified address (A-141).

use std::fmt;

use bw_core::locator::{Locator, LocatorRule};

use super::AppError;

impl AppError {
    /// No protocol adapter handles `input`.
    pub(crate) fn unsupported(input: &impl fmt::Display) -> Self {
        Self::Unsupported {
            input: input.to_string(),
            row: None,
            rule: None,
        }
    }

    /// Refuses a link whose host is an unspecified address, which names
    /// no host to download from (A-141).
    pub(crate) fn check_target(input: &Locator) -> Result<(), Self> {
        if !input.names_unspecified_address() {
            return Ok(());
        }
        Err(Self::Unsupported {
            input: input.to_string(),
            row: None,
            rule: Some(LocatorRule::UnspecifiedAddress),
        })
    }
}

/// An input refused before any protocol takes it, by the rule it broke.
pub(super) fn write(
    formatter: &mut fmt::Formatter<'_>,
    input: &str,
    rule: Option<LocatorRule>,
) -> fmt::Result {
    match rule {
        Some(LocatorRule::UnspecifiedAddress) => {
            write!(formatter, "{input} names an unspecified address, not a host")
        }
        None => write!(formatter, "no adapter downloads {input}"),
    }
}
