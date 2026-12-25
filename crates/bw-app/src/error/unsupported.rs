use std::fmt;

use bw_core::locator::{Locator, LocatorRule};

use super::AppError;

impl AppError {
    pub(crate) fn unsupported(input: &impl fmt::Display) -> Self {
        Self::Unsupported {
            input: input.to_string(),
            row: None,
            rule: None,
        }
    }

    pub(crate) fn network_path(input: String) -> Self {
        Self::Unsupported {
            input,
            row: None,
            rule: Some(LocatorRule::NetworkPath),
        }
    }

    /// An unspecified address names no host to download from.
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

pub(super) fn write(
    formatter: &mut fmt::Formatter<'_>,
    input: &str,
    rule: Option<LocatorRule>,
) -> fmt::Result {
    match rule {
        Some(LocatorRule::UnspecifiedAddress) => {
            write!(formatter, "{input} names an unspecified address, not a host")
        }
        Some(LocatorRule::NetworkPath) => {
            write!(formatter, "{input} isn't on one of this computer's own drives")
        }
        None => write!(formatter, "no adapter downloads {input}"),
    }
}
