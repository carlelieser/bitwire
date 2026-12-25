//! BEP 3's bit order, so the set is stored and sent as peers expect it.

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PieceSet {
    bits: Vec<u8>,
    len: u32,
    count: u32,
}

impl PieceSet {
    pub fn empty(len: u32) -> Self {
        Self {
            bits: vec![0; bytes_for(len)],
            len,
            count: 0,
        }
    }

    pub fn full(len: u32) -> Self {
        let mut set = Self::empty(len);
        (0..len).for_each(|piece| {
            set.insert(piece);
        });
        set
    }

    pub fn from_bitfield(bitfield: &[u8], len: u32) -> Option<Self> {
        if bitfield.len() != bytes_for(len) {
            return None;
        }
        let spare = (bytes_for(len) * 8) as u64 - u64::from(len);
        let last = bitfield.last().copied().unwrap_or(0);
        if spare > 0 && last & ((1_u16 << spare) - 1) as u8 != 0 {
            return None;
        }
        let count = bitfield.iter().map(|byte| byte.count_ones()).sum();
        Some(Self {
            bits: bitfield.to_vec(),
            len,
            count,
        })
    }

    pub fn bitfield(&self) -> &[u8] {
        &self.bits
    }

    pub fn len(&self) -> u32 {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn count(&self) -> u32 {
        self.count
    }

    pub fn is_full(&self) -> bool {
        self.count == self.len
    }

    pub fn contains(&self, piece: u32) -> bool {
        piece < self.len && self.bits[byte_of(piece)] & mask_of(piece) != 0
    }

    pub fn insert(&mut self, piece: u32) -> bool {
        let is_new = piece < self.len && !self.contains(piece);
        if is_new {
            self.bits[byte_of(piece)] |= mask_of(piece);
            self.count += 1;
        }
        is_new
    }

    pub fn remove(&mut self, piece: u32) -> bool {
        let was_held = self.contains(piece);
        if was_held {
            self.bits[byte_of(piece)] &= !mask_of(piece);
            self.count -= 1;
        }
        was_held
    }

    pub fn iter(&self) -> impl Iterator<Item = u32> + '_ {
        (0..self.len).filter(|&piece| self.contains(piece))
    }
}

fn bytes_for(len: u32) -> usize {
    len.div_ceil(8) as usize
}

fn byte_of(piece: u32) -> usize {
    (piece / 8) as usize
}

fn mask_of(piece: u32) -> u8 {
    0x80 >> (piece % 8)
}
