use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

/// Why a source was not vendored.
#[derive(Debug, PartialEq, Eq)]
pub enum VendorError {
    /// The pins file does not say what to fetch.
    Pins { path: PathBuf, reason: String },
    Io {
        operation: &'static str,
        path: PathBuf,
        reason: String,
    },
    /// A pinned URL is not one of the official upstreams.
    NotUpstream { source: String, url: String },
    Download {
        source: String,
        url: String,
        reason: String,
    },
    Size {
        source: String,
        expected: u64,
        actual: u64,
    },
    Checksum {
        source: String,
        expected: String,
        actual: String,
    },
    /// An entry of a verified archive that is never unpacked: a link, or
    /// a path that would leave its folder.
    Refused {
        source: String,
        entry: String,
        reason: &'static str,
    },
}

impl VendorError {
    pub(crate) fn io(operation: &'static str, path: &Path, error: &io::Error) -> Self {
        Self::Io {
            operation,
            path: path.to_path_buf(),
            reason: error.to_string(),
        }
    }
}

impl fmt::Display for VendorError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Pins { path, reason } => write!(formatter, "read pins {}: {reason}", path.display()),
            Self::Io {
                operation,
                path,
                reason,
            } => write!(formatter, "{operation} {}: {reason}", path.display()),
            Self::NotUpstream { source, url } => {
                write!(formatter, "{source}: {url} is not an official upstream")
            }
            Self::Download { source, url, reason } => {
                write!(formatter, "download {source} from {url}: {reason}")
            }
            Self::Size {
                source,
                expected,
                actual,
            } => write!(
                formatter,
                "{source}: the archive has {actual} bytes, not {expected}"
            ),
            Self::Checksum {
                source,
                expected,
                actual,
            } => write!(
                formatter,
                "{source}: the archive's SHA-256 is {actual}, not {expected}"
            ),
            Self::Refused {
                source,
                entry,
                reason,
            } => {
                write!(formatter, "{source}: refused {entry}: {reason}")
            }
        }
    }
}
