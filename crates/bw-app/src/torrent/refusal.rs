use std::fmt;

use bw_core::torrent::{MagnetErrorKind, MetainfoError};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TorrentRefusal {
    Metainfo(MetainfoError),
    Magnet(MagnetErrorKind),
    Priorities,
    NothingSelected,
    TwoTorrents,
    /// A temporary guard until moving a torrent job is built.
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
