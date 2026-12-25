use sha1::Sha1;
use sha2::{Digest as _, Sha256};

use super::PieceHashes;

pub const BLOCK: usize = 16 * 1024;

#[derive(Clone, Copy, Debug)]
pub struct Asked {
    pub is_v1: bool,
    pub v2_blocks: u32,
}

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
