//! Each bound is checked before the memory it guards is taken.

use super::bencode::DecodeLimits;

/// libtorrent's `load_torrent_limits::max_buffer_size`.
pub const MAX_METAINFO_BYTES: usize = 10_000_000;

/// libtorrent's decode limits; 100 deep leaves room for the folders `MAX_PATH_DEPTH` allows.
pub const DECODE: DecodeLimits = DecodeLimits {
    max_depth: 100,
    max_values: 3_000_000,
};

pub const MAX_FILES: usize = 500_000;

pub const MAX_PATH_DEPTH: usize = 64;

/// A v2 file tree names a folder once for all its files; this bounds laying those paths out.
pub const MAX_PATH_COMPONENTS: usize = 3_000_000;

pub const MAX_PATH_BYTES: usize = 32 * 1024 * 1024;

/// libtorrent's `load_torrent_limits::max_pieces`.
pub const MAX_PIECES: u64 = 0x0020_0000;

/// The smallest piece; v2 requires it, and smaller v1 pieces are refused too.
pub const MIN_PIECE_LENGTH: u64 = 16 * 1024;

pub const MAX_PIECE_LENGTH: u64 = 512 * 1024 * 1024;

pub const MAX_TRACKERS: usize = 256;

pub const MAX_WEB_SEEDS: usize = 64;

pub const MAX_SELECTED_RANGES: usize = 256;

pub const MAX_MAGNET_PEERS: usize = 64;

pub const MAX_URL_BYTES: usize = 2048;

pub const MAX_MAGNET_BYTES: usize = 64 * 1024;
