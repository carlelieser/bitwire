//! Why a torrent job is not added, or not changed.

use std::fmt;

use bw_core::torrent::{MagnetErrorKind, MetainfoError};

/// Why a torrent cannot be added; the reason alone is its text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TorrentRefusal {
    /// The `.torrent` file is not one the engine reads.
    Metainfo(MetainfoError),
    /// The magnet link is not one the engine takes.
    Magnet(MagnetErrorKind),
    /// The priorities are not one per file of the torrent, or select a
    /// file that is never written.
    Priorities,
    /// Every file is skipped; at least one must download.
    NothingSelected,
    /// `job.update` named a new name or folder: a torrent job's files
    /// stay where it laid them out (FEATURES F-2.10).
    PlaceFixed,
}

impl fmt::Display for TorrentRefusal {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Metainfo(error) => write!(formatter, "{error}"),
            Self::Magnet(kind) => formatter.write_str(kind.reason()),
            Self::Priorities => formatter.write_str("the priorities do not fit the torrent's files"),
            Self::NothingSelected => formatter.write_str("at least one file of the torrent must download"),
            Self::PlaceFixed => formatter.write_str("a torrent job's name and folder cannot change"),
        }
    }
}
