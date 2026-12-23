//! BitTorrent's data as the core reads it (FEATURES F-2.10): bencode,
//! torrents and their info hashes, and where a torrent's files go.
//! Everything here reads untrusted input, so each parser is bounded by
//! `limits`.

pub mod bencode;
mod error;
mod files;
mod info;
mod info_hash;
mod layers;
mod layout;
pub mod limits;
pub mod merkle;
mod metainfo;
mod pieces;
mod trackers;

pub use error::{MetainfoError, MetainfoErrorKind};
pub use files::Attributes;
pub use info_hash::{InfoHashes, TorrentVersion, parse_v1, parse_v2};
pub use layout::{Folder, Folders, Layout, Placed, clean_component};
pub use metainfo::{Metainfo, TorrentFile};
pub use pieces::FileSpan;
pub use trackers::{Sources, Trackers};
