use std::fmt;

use super::bencode::{DecodeError, DecodeErrorKind};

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
    /// The reason, as a person reads it.
    pub fn reason(self) -> &'static str {
        match self {
            Self::TooLarge => "the torrent is larger than 32 MiB",
            Self::Bencode(_) | Self::NotADictionary => "the file is not a torrent",
            Self::MissingInfo | Self::MissingName => "the torrent has no info section or name",
            Self::UnsupportedVersion => "the torrent uses an unknown BitTorrent version",
            Self::MissingFiles | Self::InvalidFile | Self::InvalidFileTree => {
                "the torrent's file list is invalid"
            }
            Self::EmptyPath => "a file in the torrent has no usable name",
            Self::PathTooDeep => "a file in the torrent is nested more than 64 folders deep",
            Self::PathsTooLong => "the torrent's file paths are too long in all",
            Self::SymlinkWithData => "a link in the torrent has data of its own",
            Self::TooManyFiles => "the torrent has more than 500,000 files",
            Self::SizeOverflow => "the torrent's files are too large",
            Self::InvalidPieceLength => "the torrent's piece size is invalid",
            Self::InvalidPieces | Self::InvalidPieceLayers => "the torrent's piece hashes are invalid",
            Self::TooManyPieces => "the torrent has too many pieces",
            Self::HybridMismatch => "the torrent's v1 and v2 file lists disagree",
            Self::InfoHashMismatch => "the metadata peers sent is of another torrent",
        }
    }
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
