use std::fmt;

/// Every refusal has its own kind, so clients tell them apart without
/// reading the message.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ManifestErrorKind {
    TooLarge,
    Syntax,
    UnknownKey,
    MissingKey,
    WrongType,
    TooLong,
    InvalidId,
    /// `bitwire.*` is reserved for first-party plugins.
    ReservedId,
    InvalidVersion,
    InvalidName,
    DuplicateExtension,
    UnknownKind,
    KeyNotForKind,
    NoDispatch,
    InvalidGlob,
    InvalidUrl,
    InvalidMime,
    InvalidFileExtension,
    InvalidScope,
    UnknownEvent,
    InvalidSize,
    InvalidDuration,
    BelowMinimum,
    AboveMaximum,
    UnknownCapability,
    InvalidAccess,
}

/// `path` is a key path such as `extension[1].match[0]`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ManifestError {
    pub kind: ManifestErrorKind,
    pub path: String,
    pub reason: String,
}

impl ManifestError {
    pub(crate) fn new(kind: ManifestErrorKind, path: impl Into<String>, reason: impl Into<String>) -> Self {
        Self {
            kind,
            path: path.into(),
            reason: reason.into(),
        }
    }
}

impl fmt::Display for ManifestError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.path.is_empty() {
            return write!(formatter, "invalid manifest: {}", self.reason);
        }
        write!(formatter, "invalid manifest at {}: {}", self.path, self.reason)
    }
}

impl std::error::Error for ManifestError {}
