//! Damage to a part store's own records fails the job as `internal`, never a guess or a rewrite.

use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DamagedHeader {
    Unmarked,
    Version(u16),
    Length,
    NotShared(u64),
    Twice(u64),
    PastEnd(u64),
    Unnamed(u32),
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
