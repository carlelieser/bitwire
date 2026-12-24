//! BitTorrent's data as the core reads it (FEATURES F-2.10): bencode,
//! torrents and their info hashes, magnet links, where a torrent's files
//! go, which of them download, and when seeding stops. Everything here
//! reads untrusted input, so each parser is bounded by `limits`.

pub mod announce;
pub mod bencode;
mod error;
mod files;
mod info;
mod info_hash;
mod layers;
mod layout;
pub mod limits;
mod magnet;
pub mod merkle;
mod metainfo;
mod part_store;
mod piece_set;
mod pieces;
mod seeding;
mod selection;
mod stored;
mod trackers;

pub use error::{MetainfoError, MetainfoErrorKind};
pub use files::Attributes;
pub use info_hash::{InfoHashes, TorrentVersion, parse_v1, parse_v2};
pub use layout::{Folder, Folders, Layout, Placed, clean_component};
pub use magnet::{Magnet, MagnetErrorKind};
pub use metainfo::{Metainfo, TorrentFile};
pub use part_store::{DamagedHeader, HeaderWrite, Naming, PartStoreLayout, SlotTable, StoredSpan, Taken};
pub use piece_set::PieceSet;
pub use pieces::FileSpan;
pub use seeding::{Ratio, SeedLimits, SeedProgress, SeedStop, Seeding};
pub use selection::{FilePriority, SelectedFiles, Selection};
pub use stored::{SeedLimit, StoredMetainfo, SwarmOptions, TorrentProgress, TorrentRecord};
pub use trackers::{Sources, Trackers};
