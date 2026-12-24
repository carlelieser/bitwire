use std::fmt;

use crate::manifest::{ManifestError, ManifestErrorKind};

/// Why a `.bwx` package was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PackageErrorKind {
    /// The archive is larger than [`MAX_ARCHIVE_BYTES`](super::MAX_ARCHIVE_BYTES).
    TooLarge,
    /// Not a readable zip archive.
    NotZip,
    /// A file the package format does not define.
    UnexpectedFile,
    /// A path that is absolute, climbs out, or is a link.
    UnsafePath,
    DuplicateFile,
    Encrypted,
    /// A file larger than its limit once unpacked, or all of them together.
    FileTooLarge,
    MissingManifest,
    MissingComponent,
    /// A locale or text file that is not UTF-8.
    NotText,
    Manifest(ManifestErrorKind),
    /// `plugin.wasm` is a core module or not WebAssembly at all.
    NotComponent,
    /// `plugin.wasm` does not validate.
    InvalidComponent,
    /// `plugin.wasm` holds more code than the host compiles: functions,
    /// one function's bytes or locals, or bytes of code in all.
    CodeTooLarge,
    /// The component does not export `lifecycle`, or an interface a
    /// manifest extension needs.
    MissingExport,
    /// The manifest targets another `bitwire:plugin` version.
    ApiMismatch,
    /// The manifest's `min-engine` is newer than this engine.
    EngineTooOld,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackageError {
    pub kind: PackageErrorKind,
    pub reason: String,
}

impl PackageError {
    pub(crate) fn new(kind: PackageErrorKind, reason: impl Into<String>) -> Self {
        Self {
            kind,
            reason: reason.into(),
        }
    }
}

impl From<ManifestError> for PackageError {
    fn from(error: ManifestError) -> Self {
        Self::new(PackageErrorKind::Manifest(error.kind), error.to_string())
    }
}

impl fmt::Display for PackageError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "invalid plugin package: {}", self.reason)
    }
}

impl std::error::Error for PackageError {}
