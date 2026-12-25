use std::fmt;

use crate::manifest::{ManifestError, ManifestErrorKind};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PackageErrorKind {
    TooLarge,
    NotZip,
    UnexpectedFile,
    UnsafePath,
    DuplicateFile,
    Encrypted,
    FileTooLarge,
    MissingManifest,
    MissingComponent,
    NotText,
    Manifest(ManifestErrorKind),
    NotComponent,
    InvalidComponent,
    CodeTooLarge,
    MissingExport,
    ApiMismatch,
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
