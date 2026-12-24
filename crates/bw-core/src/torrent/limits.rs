//! Bounds on what a torrent, a magnet link, or a peer may make the engine
//! hold (FEATURES F-2.10, "Untrusted metadata"). Every one is checked
//! before the memory it guards is taken.

use super::bencode::DecodeLimits;

/// The largest `.torrent` file, and the largest info dictionary a peer may
/// announce for a magnet link (`metadata_size`, BEP 9): libtorrent's
/// `load_torrent_limits::max_buffer_size`.
pub const MAX_METAINFO_BYTES: usize = 10_000_000;

/// Nesting and value counts of one decode, libtorrent's
/// `load_torrent_limits::max_decode_depth` and `max_decode_tokens`. A v2
/// file tree nests one level a folder, so 100 leaves room for the 64
/// folders `MAX_PATH_DEPTH` allows. A decode holds at most 108 MB (36
/// bytes a value, `bencode`).
pub const DECODE: DecodeLimits = DecodeLimits {
    max_depth: 100,
    max_values: 3_000_000,
};

/// Files in one torrent, padding files included.
pub const MAX_FILES: usize = 500_000;

/// Folders a file may sit in below the torrent's own folder.
pub const MAX_PATH_DEPTH: usize = 64;

/// Path components over every file, each file's counted whole: a v2 file
/// tree names a folder once for all the files in it, and this keeps the
/// work of laying those paths out within a bound.
pub const MAX_PATH_COMPONENTS: usize = 3_000_000;

/// Bytes of path components over every file, each file's counted whole.
pub const MAX_PATH_BYTES: usize = 32 * 1024 * 1024;

/// Pieces in one torrent, libtorrent's `load_torrent_limits::max_pieces`.
pub const MAX_PIECES: u64 = 0x0020_0000;

/// The smallest piece; v2 requires it, and smaller v1 pieces are refused too.
pub const MIN_PIECE_LENGTH: u64 = 16 * 1024;

pub const MAX_PIECE_LENGTH: u64 = 512 * 1024 * 1024;

/// Tracker URLs kept, over every tier, from a torrent or a magnet link.
pub const MAX_TRACKERS: usize = 256;

/// Web seeds kept from a torrent or a magnet link.
pub const MAX_WEB_SEEDS: usize = 64;

/// Indices and ranges a magnet link's `so` may name.
pub const MAX_SELECTED_RANGES: usize = 256;

/// Peer addresses kept from a magnet link (`x.pe`).
pub const MAX_MAGNET_PEERS: usize = 64;

/// The longest tracker or web seed URL kept.
pub const MAX_URL_BYTES: usize = 2048;

/// The longest magnet link accepted.
pub const MAX_MAGNET_BYTES: usize = 64 * 1024;
