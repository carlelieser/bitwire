//! Piece hashes: SHA-1 over a whole piece (v1, BEP 3) and SHA-256 over
//! each 16 KiB block of its data (v2, BEP 52), the last block as short as
//! the data.

use sha1::Sha1;
use sha2::{Digest as _, Sha256};

use super::PieceHashes;

/// The block size of v2 hash trees.
pub const BLOCK: usize = 16 * 1024;

/// Which hashes of a piece libtorrent asked for.
#[derive(Clone, Copy, Debug)]
pub struct Asked {
    pub is_v1: bool,
    /// How many 16 KiB blocks of the piece's data to hash with SHA-256.
    pub v2_blocks: u32,
}

/// `piece` holds the whole piece; its first `data_len` bytes are what v2
/// hashes.
pub fn piece_hashes(piece: &[u8], data_len: usize, asked: Asked) -> PieceHashes {
    let v1 = asked.is_v1.then(|| Sha1::digest(piece).into());
    let data = &piece[..data_len.min(piece.len())];
    let v2 = data
        .chunks(BLOCK)
        .take(asked.v2_blocks as usize)
        .map(block_hash)
        .collect();
    PieceHashes { v1, v2 }
}

pub fn block_hash(block: &[u8]) -> [u8; 32] {
    Sha256::digest(block).into()
}
