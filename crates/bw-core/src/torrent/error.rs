use std::borrow::Cow;
use std::fmt;

use super::bencode::{DecodeError, DecodeErrorKind};
use super::limits::{MAX_FILES, MAX_METAINFO_BYTES, MAX_PATH_DEPTH};

/// Why bytes are not a torrent the engine accepts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MetainfoErrorKind {
    /// Larger than `MAX_METAINFO_BYTES`.
    TooLarge,
    Bencode(DecodeErrorKind),
    NotADictionary,
    MissingInfo,
    MissingName,
    /// `meta version` names a version other than 2.
    UnsupportedVersion,
    /// Neither a v1 file list nor a v2 file tree.
    MissingFiles,
    InvalidFile,
    InvalidFileTree,
    /// A path with no component left once `.`, `..`, and empty ones are out.
    EmptyPath,
    PathTooDeep,
    /// The files' paths, spelled out, are past `MAX_PATH_COMPONENTS` or
    /// `MAX_PATH_BYTES`.
    PathsTooLong,
    /// A symlink (BEP 47) with bytes of its own.
    SymlinkWithData,
    TooManyFiles,
    /// The sizes add up past what a file system can hold.
    SizeOverflow,
    InvalidPieceLength,
    /// `pieces` is not one SHA-1 per piece.
    InvalidPieces,
    TooManyPieces,
    /// A v2 file's piece layer is missing its hashes or does not hash to
    /// the file's `pieces root`.
    InvalidPieceLayers,
    /// A hybrid torrent's v1 files and v2 files disagree.
    HybridMismatch,
    /// Metadata peers sent is not of the torrent the job names.
    InfoHashMismatch,
}

impl MetainfoErrorKind {
    /// The reason, as a person reads it; a bound it names is the one held.
    pub fn reason(self) -> Cow<'static, str> {
        match self {
            Self::TooLarge => {
                format!("the torrent is larger than {} bytes", grouped(MAX_METAINFO_BYTES)).into()
            }
            Self::PathTooDeep => {
                format!("a file in the torrent is nested more than {MAX_PATH_DEPTH} folders deep").into()
            }
            Self::TooManyFiles => format!("the torrent has more than {} files", grouped(MAX_FILES)).into(),
            Self::Bencode(_) | Self::NotADictionary => Cow::Borrowed("the file is not a torrent"),
            Self::MissingInfo | Self::MissingName => Cow::Borrowed("the torrent has no info section or name"),
            Self::UnsupportedVersion => Cow::Borrowed("the torrent uses an unknown BitTorrent version"),
            Self::MissingFiles | Self::InvalidFile | Self::InvalidFileTree => {
                Cow::Borrowed("the torrent's file list is invalid")
            }
            Self::EmptyPath => Cow::Borrowed("a file in the torrent has no usable name"),
            Self::PathsTooLong => Cow::Borrowed("the torrent's file paths are too long in all"),
            Self::SymlinkWithData => Cow::Borrowed("a link in the torrent has data of its own"),
            Self::SizeOverflow => Cow::Borrowed("the torrent's files are too large"),
            Self::InvalidPieceLength => Cow::Borrowed("the torrent's piece size is invalid"),
            Self::InvalidPieces | Self::InvalidPieceLayers => {
                Cow::Borrowed("the torrent's piece hashes are invalid")
            }
            Self::TooManyPieces => Cow::Borrowed("the torrent has too many pieces"),
            Self::HybridMismatch => Cow::Borrowed("the torrent's v1 and v2 file lists disagree"),
            Self::InfoHashMismatch => Cow::Borrowed("the metadata peers sent is of another torrent"),
        }
    }
}

/// `number` with a comma before each group of three digits.
fn grouped(number: usize) -> String {
    let digits = number.to_string();
    let mut written = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, digit) in digits.chars().enumerate() {
        let is_group_start = (digits.len() - index).is_multiple_of(3);
        if index > 0 && is_group_start {
            written.push(',');
        }
        written.push(digit);
    }
    written
}

/// A torrent the engine refuses, and the file the refusal is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MetainfoError {
    pub kind: MetainfoErrorKind,
    /// The index of the file, in the torrent's own order.
    pub file: Option<usize>,
}

impl MetainfoError {
    pub(crate) fn new(kind: MetainfoErrorKind) -> Self {
        Self { kind, file: None }
    }

    pub(crate) fn at(kind: MetainfoErrorKind, file: usize) -> Self {
        Self {
            kind,
            file: Some(file),
        }
    }
}

impl From<DecodeError> for MetainfoError {
    fn from(error: DecodeError) -> Self {
        Self::new(MetainfoErrorKind::Bencode(error.kind))
    }
}

impl fmt::Display for MetainfoError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.file {
            Some(file) => write!(formatter, "invalid torrent (file {file}): {}", self.kind.reason()),
            None => write!(formatter, "invalid torrent: {}", self.kind.reason()),
        }
    }
}

impl std::error::Error for MetainfoError {}
