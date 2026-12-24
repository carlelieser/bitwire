//! Why a part store is not one Bitwire can trust: damage to its own
//! records, which fails the job as `internal`, never a guess or a rewrite.

use std::fmt;

/// A part store whose header does not fit its torrent or its job.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DamagedHeader {
    /// The header does not start with the store's mark.
    Unmarked,
    /// A version this build does not read.
    Version(u16),
    /// The store does not hold the whole header, or the header names more
    /// slots than it has room for.
    Length,
    /// An entry names a piece that no two written files share.
    NotShared(u64),
    /// Two slots name the same piece.
    Twice(u64),
    /// The named slot of a verified piece starts past the store's end.
    PastEnd(u64),
    /// A verified piece the store should hold has no named slot.
    Unnamed(u32),
    /// The store holds fewer bytes than a header's prefix, but pieces of
    /// the job are verified.
    Missing,
}

impl fmt::Display for DamagedHeader {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unmarked => formatter.write_str("the part store's header has no mark"),
            Self::Version(version) => write!(formatter, "the part store's header has version {version}"),
            Self::Length => formatter.write_str("the part store's header has the wrong length"),
            Self::NotShared(piece) => write!(
                formatter,
                "the part store names piece {piece}, which it never holds"
            ),
            Self::Twice(piece) => write!(formatter, "the part store names piece {piece} twice"),
            Self::PastEnd(piece) => write!(
                formatter,
                "the part store's slot of piece {piece} is past its end"
            ),
            Self::Unnamed(piece) => {
                write!(formatter, "the part store has no slot for verified piece {piece}")
            }
            Self::Missing => formatter.write_str("the part store has no header, but pieces are verified"),
        }
    }
}

impl std::error::Error for DamagedHeader {}
