use std::time::Duration;

use bw_core::units::{parse_duration, parse_size};

use super::error::{ManifestError, ManifestErrorKind};
use super::section::Section;

pub const DEFAULT_MEMORY: u64 = 64 << 20;
pub const MAX_MEMORY: u64 = 256 << 20;
/// Each call kind caps the manifest's timeout at its own maximum.
pub const MAX_TIMEOUT: Duration = Duration::from_secs(60 * 60);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    pub memory: u64,
    /// The timeout of every call, each capped at its kind's maximum; `None`
    /// uses each kind's default.
    pub timeout: Option<Duration>,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            memory: DEFAULT_MEMORY,
            timeout: None,
        }
    }
}

pub(crate) fn read(section: Option<Section<'_>>) -> Result<Limits, ManifestError> {
    let Some(section) = section else {
        return Ok(Limits::default());
    };
    let limits = Limits {
        memory: memory(&section)?,
        timeout: timeout(&section)?,
    };
    section.finish()?;
    Ok(limits)
}

fn memory(section: &Section<'_>) -> Result<u64, ManifestError> {
    let Some(text) = section.string("memory")? else {
        return Ok(DEFAULT_MEMORY);
    };
    let memory = parse_size(text).filter(|memory| *memory > 0).ok_or_else(|| {
        section.error(
            ManifestErrorKind::InvalidSize,
            "memory",
            "is not a size such as 64MiB",
        )
    })?;
    if memory > MAX_MEMORY {
        return Err(section.error(ManifestErrorKind::AboveMaximum, "memory", "is more than 256MiB"));
    }
    Ok(memory)
}

fn timeout(section: &Section<'_>) -> Result<Option<Duration>, ManifestError> {
    let Some(text) = section.string("timeout")? else {
        return Ok(None);
    };
    let timeout = parse_duration(text)
        .filter(|timeout| !timeout.is_zero())
        .ok_or_else(|| {
            section.error(
                ManifestErrorKind::InvalidDuration,
                "timeout",
                "is not a duration such as 10s",
            )
        })?;
    if timeout > MAX_TIMEOUT {
        return Err(section.error(ManifestErrorKind::AboveMaximum, "timeout", "is longer than 60m"));
    }
    Ok(Some(timeout))
}
