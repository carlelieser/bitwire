//! Which blocks of a resource are on disk (ARCHITECTURE §5, §7.2).

mod plan;
mod shown;

use std::fmt;
use std::ops::Range;

use roaring::RoaringBitmap;

pub use plan::{Halves, initial, split};
pub use shown::{MAX_SHOWN_RANGES, Shown, ShownBound, shown};

/// Progress is tracked in blocks of this many bytes; the last block of a
/// resource may be shorter.
pub const BLOCK_SIZE: u64 = 64 * 1024;

/// The completed blocks of one resource of known size, and those dropped
/// after failing a per-chunk checksum and not yet written again.
#[derive(Clone, Debug, PartialEq)]
pub struct SegmentMap {
    size: u64,
    complete: RoaringBitmap,
    failed: RoaringBitmap,
}

/// Block totals for the detail pane's segment map label.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub complete: u64,
    pub in_progress: u64,
    pub total: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SegmentMapError {
    /// The stored bytes are not a bitmap.
    Corrupt(String),
    /// The bitmap names a block past the end of the resource.
    BlockOutOfRange { block: u32, block_count: u64 },
    /// More blocks than a bitmap can index (resources over 256 TiB).
    TooLarge { size: u64 },
}

impl fmt::Display for SegmentMapError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Corrupt(reason) => write!(formatter, "segment map does not decode: {reason}"),
            Self::BlockOutOfRange { block, block_count } => {
                write!(formatter, "segment map names block {block} of {block_count}")
            }
            Self::TooLarge { size } => {
                write!(formatter, "a {size}-byte resource has too many blocks to track")
            }
        }
    }
}

impl std::error::Error for SegmentMapError {}

impl SegmentMap {
    /// An empty map: nothing on disk yet.
    pub fn new(size: u64) -> Result<Self, SegmentMapError> {
        if size.div_ceil(BLOCK_SIZE) > u64::from(u32::MAX) {
            return Err(SegmentMapError::TooLarge { size });
        }
        Ok(Self {
            size,
            complete: RoaringBitmap::new(),
            failed: RoaringBitmap::new(),
        })
    }

    /// Reads a map that [`SegmentMap::encode`] wrote for a resource of
    /// `size`: the complete blocks, then the failed ones if any follow.
    pub fn decode(size: u64, bytes: &[u8]) -> Result<Self, SegmentMapError> {
        let mut map = Self::new(size)?;
        let mut reader = bytes;
        map.complete = map.read_blocks(&mut reader)?;
        if !reader.is_empty() {
            map.failed = map.read_blocks(&mut reader)?;
        }
        Ok(map)
    }

    fn read_blocks(&self, reader: &mut &[u8]) -> Result<RoaringBitmap, SegmentMapError> {
        let blocks = RoaringBitmap::deserialize_from(reader)
            .map_err(|error| SegmentMapError::Corrupt(error.to_string()))?;
        let block_count = self.block_count();
        match blocks.max() {
            Some(block) if u64::from(block) >= block_count => {
                Err(SegmentMapError::BlockOutOfRange { block, block_count })
            }
            _ => Ok(blocks),
        }
    }

    /// The complete blocks, followed by the failed ones when there are any,
    /// so a map without failures reads as it always did.
    pub fn encode(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(self.complete.serialized_size());
        write_blocks(&self.complete, &mut bytes);
        if !self.failed.is_empty() {
            write_blocks(&self.failed, &mut bytes);
        }
        bytes
    }

    pub fn size(&self) -> u64 {
        self.size
    }

    pub fn block_count(&self) -> u64 {
        self.size.div_ceil(BLOCK_SIZE)
    }

    /// Records `range` as on disk. Only blocks it covers entirely count, so a
    /// half-written block is fetched again after a crash.
    pub fn mark_complete(&mut self, range: Range<u64>) {
        let end = range.end.min(self.size);
        let first = range.start.div_ceil(BLOCK_SIZE);
        let last = if end == self.size {
            self.block_count()
        } else {
            end / BLOCK_SIZE
        };
        if first < last {
            let blocks = block_index(first)..block_index(last);
            self.complete.insert_range(blocks.clone());
            self.failed.remove_range(blocks);
        }
    }

    /// Flags the blocks `range` touches that are not complete, after its
    /// bytes failed a per-chunk checksum. A complete block holds bytes that
    /// passed their own checks and stays; a flagged one is cleared once
    /// it completes.
    pub fn mark_failed(&mut self, range: Range<u64>) {
        let end = range.end.min(self.size);
        let first = range.start / BLOCK_SIZE;
        let last = end.div_ceil(BLOCK_SIZE);
        if first < last {
            let mut touched = RoaringBitmap::new();
            touched.insert_range(block_index(first)..block_index(last));
            self.failed |= touched - &self.complete;
        }
    }

    /// The bytes of the failed blocks, in order, not touching.
    pub fn failed(&self) -> Vec<Range<u64>> {
        runs(&self.failed)
            .into_iter()
            .map(|(first, last)| {
                u64::from(first) * BLOCK_SIZE..((u64::from(last) + 1) * BLOCK_SIZE).min(self.size)
            })
            .collect()
    }

    pub fn is_complete(&self) -> bool {
        self.complete.len() == self.block_count()
    }

    pub fn completed_bytes(&self) -> u64 {
        let full = self.complete.len() * BLOCK_SIZE;
        let last = self.block_count().checked_sub(1).map(block_index);
        match last {
            Some(block) if self.complete.contains(block) => {
                full - (self.block_count() * BLOCK_SIZE - self.size)
            }
            _ => full,
        }
    }

    /// The byte ranges still to fetch, in order; each starts on a block
    /// boundary and ends on one or at the end of the resource.
    pub fn missing(&self) -> Vec<Range<u64>> {
        let mut missing = Vec::new();
        let mut start = 0;
        for (first, last) in runs(&self.complete) {
            let run_start = u64::from(first) * BLOCK_SIZE;
            if start < run_start {
                missing.push(start..run_start);
            }
            start = ((u64::from(last) + 1) * BLOCK_SIZE).min(self.size);
        }
        if start < self.size {
            missing.push(start..self.size);
        }
        missing
    }

    /// Totals, counting a block as in progress when an `in_flight` range
    /// touches it and it is not complete.
    pub fn counts(&self, in_flight: &[Range<u64>]) -> Counts {
        let mut touched = RoaringBitmap::new();
        for range in in_flight
            .iter()
            .filter(|range| range.start < range.end.min(self.size))
        {
            let first = range.start.div_ceil(BLOCK_SIZE);
            let last = range.end.min(self.size).div_ceil(BLOCK_SIZE);
            touched.insert_range(block_index(first)..block_index(last));
        }
        Counts {
            complete: self.complete.len(),
            in_progress: (touched - &self.complete).len(),
            total: self.block_count(),
        }
    }
}

fn write_blocks(blocks: &RoaringBitmap, bytes: &mut Vec<u8>) {
    blocks
        .serialize_into(bytes)
        .expect("writing to a Vec cannot fail");
}

/// Maximal runs of consecutive blocks, as inclusive `(first, last)` pairs.
fn runs(blocks: &RoaringBitmap) -> Vec<(u32, u32)> {
    let mut runs: Vec<(u32, u32)> = Vec::new();
    for block in blocks {
        match runs.last_mut() {
            Some((_, last)) if *last + 1 == block => *last = block,
            _ => runs.push((block, block)),
        }
    }
    runs
}

/// Block indices fit in `u32`: `SegmentMap::new` refuses larger resources.
fn block_index(block: u64) -> u32 {
    u32::try_from(block).expect("block count checked in SegmentMap::new")
}
