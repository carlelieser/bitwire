//! BitTorrent's data as the core reads it (FEATURES F-2.10): bencode and
//! info hashes. Everything here reads untrusted input, so each parser is
//! bounded by `limits`.

pub mod bencode;
mod info_hash;
pub mod limits;

pub use info_hash::{InfoHashes, TorrentVersion, parse_v1, parse_v2};
