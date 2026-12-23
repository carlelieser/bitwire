//! Where each byte of a torrent's piece space is kept: in a part the core
//! prepared (a file's own, or the job's part store), nowhere (padding, and
//! the gaps v2 leaves so every file starts on a piece), or in no part at
//! all.

use std::ops::Range;

use bw_core::path::PartHandle;
use bw_core::torrent::{Metainfo, PartStoreLayout};

/// Where a run of the piece space goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// In `part`, from `offset` on.
    Part { part: PartHandle, offset: u64 },
    /// Zeros that are never kept: padding.
    Zeros,
    /// Bytes of a file the session holds no part for.
    Absent,
}

/// One run of the piece space.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Region {
    pub start: u64,
    pub len: u64,
    pub target: Target,
}

impl Region {
    fn end(&self) -> u64 {
        self.start + self.len
    }
}

/// A torrent's piece space, cut into regions that cover it from 0 without
/// a gap.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    piece_length: u64,
    regions: Vec<Region>,
}

impl Layout {
    /// The torrent's files in its order, each kept as `targets` says;
    /// padding files and the gaps between v2 files are zeros whatever
    /// their target. `None` when `targets` does not name every file.
    pub fn of_torrent(torrent: &Metainfo, targets: &[Target]) -> Option<Self> {
        if targets.len() != torrent.files().len() {
            return None;
        }
        let mut regions = Vec::with_capacity(targets.len());
        let mut at = 0;
        for (file, target) in torrent.files().iter().zip(targets) {
            if file.offset > at {
                regions.push(region(at, file.offset - at, Target::Zeros));
            }
            let kept = if file.is_written() { *target } else { Target::Zeros };
            if file.size > 0 {
                regions.push(region(file.offset, file.size, kept));
            }
            at = file.offset + file.size;
        }
        Some(Self {
            piece_length: torrent.piece_length(),
            regions,
        })
    }

    /// The layout a swarm job's session writes: each file in its part;
    /// the bytes of a written file without one in `part_store`, where
    /// [`PartStoreLayout`] places them when a piece shares them with
    /// another file, and absent elsewhere. `None` when `parts` does not
    /// name every file.
    pub fn of_job(torrent: &Metainfo, parts: &[Option<PartHandle>], part_store: Option<PartHandle>) -> Option<Self> {
        if parts.len() != torrent.files().len() {
            return None;
        }
        let targets = parts.iter().map(|part| match part {
            Some(part) => Target::Part {
                part: *part,
                offset: 0,
            },
            None => Target::Absent,
        });
        let mut layout = Self::of_torrent(torrent, &targets.collect::<Vec<_>>())?;
        if let Some(part) = part_store {
            let store = PartStore {
                part,
                placed: PartStoreLayout::of(torrent),
            };
            let skipped = (0..parts.len()).filter(|&file| parts[file].is_none());
            for file in skipped {
                layout.store_edges(torrent, file, &store);
            }
        }
        Some(layout)
    }

    /// Moves the bytes of `file` the part store keeps out of its absent run.
    fn store_edges(&mut self, torrent: &Metainfo, file: usize, store: &PartStore) {
        let offset = torrent.files()[file].offset;
        for span in store.placed.spans_of_file(torrent, file) {
            let start = offset + span.file.start;
            let target = Target::Part {
                part: store.part,
                offset: span.store.start,
            };
            self.carve(region(start, span.file.end - span.file.start, target));
        }
    }

    /// Puts `carved` in place of the bytes it covers of one absent region.
    fn carve(&mut self, carved: Region) {
        let index = self.regions.partition_point(|region| region.end() <= carved.start);
        let Some(&within) = self.regions.get(index) else {
            return;
        };
        let is_inside = within.target == Target::Absent && carved.end() <= within.end();
        if !is_inside {
            return;
        }
        let before = region(within.start, carved.start - within.start, Target::Absent);
        let after = region(carved.end(), within.end() - carved.end(), Target::Absent);
        let pieces = [before, carved, after].into_iter().filter(|part| part.len > 0);
        self.regions.splice(index..=index, pieces);
    }

    pub fn piece_length(&self) -> u64 {
        self.piece_length
    }

    /// Where the piece space ends.
    pub fn end(&self) -> u64 {
        self.regions.last().map_or(0, Region::end)
    }

    /// The bytes of `piece` from `offset`, `len` long, in the piece space;
    /// `None` past the end.
    pub fn span(&self, piece: u32, offset: u32, len: u64) -> Option<Range<u64>> {
        let start = u64::from(piece) * self.piece_length + u64::from(offset);
        let end = start.checked_add(len)?;
        (end <= self.end()).then_some(start..end)
    }

    /// All of `piece`'s bytes: the last piece is shorter.
    pub fn piece(&self, piece: u32) -> Option<Range<u64>> {
        let start = u64::from(piece) * self.piece_length;
        (start < self.end()).then(|| start..self.end().min(start + self.piece_length))
    }

    /// The bytes of `piece` up to the end of its last byte that is not
    /// padding: what v2 hashes in blocks.
    pub fn piece_data(&self, piece: u32) -> Option<Range<u64>> {
        let whole = self.piece(piece)?;
        let data_end = self
            .slices(whole.clone())
            .filter(|(target, _)| *target != Target::Zeros)
            .map(|(_, range)| range.end)
            .max()?;
        Some(whole.start..data_end)
    }

    /// The runs of `range` in order, each with its bytes in the piece
    /// space and its target; a part's offset is where the run starts in it.
    pub fn slices(&self, range: Range<u64>) -> impl Iterator<Item = (Target, Range<u64>)> + '_ {
        let first = self.regions.partition_point(|region| region.end() <= range.start);
        self.regions[first..]
            .iter()
            .take_while(move |region| region.start < range.end)
            .map(move |region| {
                let start = range.start.max(region.start);
                let target = match region.target {
                    Target::Part { part, offset } => Target::Part {
                        part,
                        offset: offset + (start - region.start),
                    },
                    other => other,
                };
                (target, start..range.end.min(region.end()))
            })
    }

    /// Each part the layout writes to, once.
    pub fn parts(&self) -> Vec<PartHandle> {
        let mut parts: Vec<PartHandle> = Vec::new();
        for region in &self.regions {
            if let Target::Part { part, .. } = region.target
                && !parts.contains(&part)
            {
                parts.push(part);
            }
        }
        parts
    }
}

/// The job's part store and where it keeps bytes.
struct PartStore {
    part: PartHandle,
    placed: PartStoreLayout,
}

fn region(start: u64, len: u64, target: Target) -> Region {
    Region { start, len, target }
}
