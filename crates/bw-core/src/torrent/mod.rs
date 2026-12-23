//! BitTorrent's data as the core reads it (FEATURES F-2.10): bencode,
//! info hashes, and where a torrent's files go. Everything here reads
//! untrusted input, so each parser is bounded by `limits`.

pub mod bencode;
mod info_hash;
mod layout;
pub mod limits;

pub use info_hash::{InfoHashes, TorrentVersion, parse_v1, parse_v2};
pub use layout::{Folder, Folders, Layout, Placed, clean_component};
