use std::fmt;

/// Why a manifest was refused. Every refusal has its own kind, so clients
/// tell them apart without reading the message.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ManifestErrorKind {
    /// Larger than [`MAX_MANIFEST_BYTES`](super::MAX_MANIFEST_BYTES).
    TooLarge,
    /// Not UTF-8, or not TOML.
    Syntax,
    /// A key the manifest format does not define.
    UnknownKey,
    MissingKey,
    /// A value of the wrong TOML type.
    WrongType,
    /// A string longer than its limit, or a list with too many items.
    TooLong,
    InvalidId,
    /// An id in the `bitwire.*` namespace, which is reserved for first-party plugins.
    ReservedId,
    InvalidVersion,
    /// An extension `name` outside `[a-z0-9-]{1,32}`.
    InvalidName,
    /// Two extensions of one kind with the same name, or a second `ui`.
    DuplicateExtension,
    UnknownKind,
    /// A key that belongs to another extension kind.
    KeyNotForKind,
    /// A resolver with none of `match`, `mime`, `extensions`, or `magnet = true`.
    NoDispatch,
    InvalidGlob,
    /// Not an absolute `http` or `https` URL.
    InvalidUrl,
    InvalidMime,
    InvalidFileExtension,
    InvalidScope,
    UnknownEvent,
    InvalidSize,
    InvalidDuration,
    /// A value below the least the format allows, such as a 1-minute interval.
    BelowMinimum,
    /// A value above the host maximum (PLUGINS §3.2).
    AboveMaximum,
    UnknownCapability,
    InvalidAccess,
}

/// A refused manifest: what was wrong, and where, as a key path such as
/// `extension[1].match[0]`.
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
