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
    /// The link's hashes name two torrents other jobs have, one by each
    /// hash, as no torrent's own link does.
    TwoTorrents,
    /// `job.update` named a new name or folder for a torrent job: a
    /// temporary guard until the torrent move is built (ARCHITECTURE
    /// §6.3, "Move guard").
    PlaceFixed,
}

impl fmt::Display for TorrentRefusal {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Metainfo(error) => write!(formatter, "{error}"),
            Self::Magnet(kind) => formatter.write_str(kind.reason()),
            Self::Priorities => formatter.write_str("the priorities do not fit the torrent's files"),
            Self::NothingSelected => formatter.write_str("at least one file of the torrent must download"),
            Self::TwoTorrents => formatter.write_str("the link's hashes name two different torrents"),
            Self::PlaceFixed => formatter.write_str("moving or renaming a torrent job is not built yet"),
        }
    }
}
