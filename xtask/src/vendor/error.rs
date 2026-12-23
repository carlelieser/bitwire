use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

use super::tree::TreeError;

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
    /// The archive's size is not the pinned one.
    Size(Mismatch<u64>),
    /// The archive's SHA-256 is not the pinned one.
    Checksum(Mismatch<String>),
    /// An entry of a verified archive that is never unpacked: a link, or
    /// a path that would leave its folder.
    Refused {
        source: String,
        entry: String,
        reason: &'static str,
    },
    /// The unpacked tree could not be listed.
    Tree { source: String, error: TreeError },
    /// The SHA-256 of the unpacked tree's manifest is not the pinned one.
    TreeChecksum(Mismatch<String>),
}

/// A pinned value of a source, and the one found.
#[derive(Debug, PartialEq, Eq)]
pub struct Mismatch<T> {
    pub source: String,
    pub expected: T,
    pub actual: T,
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
            Self::Size(size) => size.describe(formatter, "the archive's size"),
            Self::Checksum(sum) => sum.describe(formatter, "the archive's SHA-256"),
            Self::Refused {
                source,
                entry,
                reason,
            } => {
                write!(formatter, "{source}: refused {entry}: {reason}")
            }
            Self::Tree { source, error } => write!(formatter, "{source}: {error}"),
            Self::TreeChecksum(sum) => sum.describe(formatter, "the SHA-256 of the unpacked tree's manifest"),
        }
    }
}

impl<T: fmt::Display> Mismatch<T> {
    fn describe(&self, formatter: &mut fmt::Formatter<'_>, what: &str) -> fmt::Result {
        let Self {
            source,
            expected,
            actual,
        } = self;
        write!(formatter, "{source}: {what} is {actual}, not {expected}")
    }
}
