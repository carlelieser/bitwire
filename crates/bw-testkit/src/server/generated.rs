//! A body made from a seed as it is sent, so a body of any size is never
//! held in memory: each byte depends only on the seed and its offset.

use std::ops::Range;

use bytes::{BufMut, Bytes, BytesMut};
use sha2::{Digest, Sha256};

/// splitmix64's step.
const GAMMA: u64 = 0x9e37_79b9_7f4a_7c15;
/// Bytes hashed at a time by [`Generated::sha256`].
const DIGEST_CHUNK: u64 = 1 << 20;

/// `len` bytes of seeded content.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Generated {
    pub seed: u64,
    pub len: u64,
}

impl Generated {
    /// The bytes at `range`, cut to the content's length.
    pub fn read(&self, range: Range<u64>) -> Bytes {
        let end = range.end.min(self.len);
        let mut at = range.start.min(end);
        let mut bytes = BytesMut::with_capacity(usize::try_from(end - at).expect("a range fits in memory"));
        while at < end {
            let word = word(self.seed, at / 8);
            let from = (at % 8) as usize;
            let to = 8.min(from as u64 + end - at) as usize;
            bytes.put_slice(&word[from..to]);
            at += (to - from) as u64;
        }
        bytes.freeze()
    }

    /// The SHA-256 of the whole content, in lower-case hex.
    pub fn sha256(&self) -> String {
        let mut hasher = Sha256::new();
        let mut at = 0;
        while at < self.len {
            let end = (at + DIGEST_CHUNK).min(self.len);
            hasher.update(self.read(at..end));
            at = end;
        }
        hasher
            .finalize()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect()
    }
}

/// The 8 bytes of word `index`: splitmix64's output at that step.
fn word(seed: u64, index: u64) -> [u8; 8] {
    let mut mixed = seed.wrapping_add(index.wrapping_add(1).wrapping_mul(GAMMA));
    mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    (mixed ^ (mixed >> 31)).to_le_bytes()
}
