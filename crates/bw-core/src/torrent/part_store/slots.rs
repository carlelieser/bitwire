//! The part store's slot table: which slot each shared piece holds, as
//! the header names it, and the slots taken since it was read.

use std::fmt;
use std::ops::Range;

use super::super::metainfo::Metainfo;
use super::super::pieces::FileSpan;
use super::{HEADER_ENTRY, HEADER_PREFIX, PartStoreLayout};

/// What a part store's header starts with.
const MARK: [u8; 4] = *b"BWPS";

/// The slots of one torrent's part store.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SlotTable {
    layout: PartStoreLayout,
    /// The slot of each shared piece, by its rank among them.
    slots: Vec<Option<u32>>,
    is_taken: Vec<bool>,
    /// The lowest slot no piece holds.
    next_free: u32,
}

/// Bytes of one file the part store holds for one shared piece.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredSpan {
    pub piece: u64,
    /// Offsets within the part store.
    pub store: Range<u64>,
    /// Offsets within the file.
    pub file: Range<u64>,
}

/// A header that is not one of this torrent's part store.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DamagedHeader;

impl fmt::Display for DamagedHeader {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("the part store's header does not fit its torrent")
    }
}

impl std::error::Error for DamagedHeader {}

impl SlotTable {
    /// The table of a store no piece was written to.
    pub fn new(layout: PartStoreLayout) -> Self {
        let count = layout.shared.len();
        Self {
            layout,
            slots: vec![None; count],
            is_taken: vec![false; count],
            next_free: 0,
        }
    }

    /// The slots `header`, the store's first `header_len` bytes, names; a
    /// slot it does not name is free.
    pub fn read(layout: PartStoreLayout, header: &[u8]) -> Result<Self, DamagedHeader> {
        let mut table = Self::new(layout);
        let count = table.slots.len();
        let (prefix, entries) = header
            .split_at_checked(HEADER_PREFIX as usize)
            .ok_or(DamagedHeader)?;
        let is_ours = prefix[..4] == MARK && prefix[4..] == to_bytes(count)?;
        if !is_ours || entries.len() != count * HEADER_ENTRY as usize {
            return Err(DamagedHeader);
        }
        for (rank, entry) in entries.chunks_exact(HEADER_ENTRY as usize).enumerate() {
            let value = u32::from_le_bytes(entry.try_into().map_err(|_| DamagedHeader)?);
            if let Some(slot) = value.checked_sub(1) {
                table.hold(rank, slot)?;
            }
        }
        Ok(table)
    }

    /// The whole header naming the slots taken: what a new store starts
    /// with.
    pub fn header(&self) -> Vec<u8> {
        let count = to_bytes(self.slots.len()).expect("a bounded piece count");
        let entries = self.slots.iter().flat_map(|slot| entry(*slot));
        MARK.into_iter().chain(count).chain(entries).collect()
    }

    pub fn layout(&self) -> &PartStoreLayout {
        &self.layout
    }

    /// Where piece `piece`'s slot starts, once it has one.
    pub fn slot(&self, piece: u64) -> Option<u64> {
        let slot = self.slots[self.layout.rank(piece)?]?;
        Some(self.layout.header_len() + u64::from(slot) * self.layout.piece_length)
    }

    /// Piece `piece`'s slot, taking the lowest free one when it has none;
    /// `None` for a piece that holds bytes of one written file at most,
    /// which never needs the store.
    pub fn take(&mut self, piece: u64) -> Option<u64> {
        let rank = self.layout.rank(piece)?;
        if self.slots[rank].is_none() {
            let free = self.next_free;
            self.hold(rank, free).expect("a free slot is in range");
        }
        self.slot(piece)
    }

    /// The header's bytes that name piece `piece`'s slot, and their offset
    /// in the store; `None` while it has no slot. They are written once the
    /// slot's bytes are flushed, and flushed before the piece is reported
    /// verified.
    pub fn entry(&self, piece: u64) -> Option<(u64, [u8; 4])> {
        let rank = self.layout.rank(piece)?;
        let slot = self.slots[rank]?;
        let offset = HEADER_PREFIX + HEADER_ENTRY * rank as u64;
        Some((offset, entry(Some(slot))))
    }

    /// How many slots pieces hold.
    pub fn taken(&self) -> usize {
        self.slots.iter().flatten().count()
    }

    /// Where in the store the bytes of `span`, one span of piece `piece`
    /// in `torrent`, go; `None` while the piece has no slot.
    pub fn place(&self, torrent: &Metainfo, piece: u64, span: &FileSpan) -> Option<Range<u64>> {
        let slot = self.slot(piece)?;
        let file = torrent.files().get(span.file)?;
        let within = file.offset + span.range.start - piece * self.layout.piece_length;
        let start = slot + within;
        Some(start..start + (span.range.end - span.range.start))
    }

    /// The bytes of file `file` the store holds, one span per shared piece
    /// of the file that has a slot: what the core moves into the file's
    /// part when the file is selected after those pieces were verified.
    pub fn spans_of_file(&self, torrent: &Metainfo, file: usize) -> Vec<StoredSpan> {
        let pieces = torrent.pieces_of_file(file);
        let mut edges = vec![pieces.start, pieces.end.saturating_sub(1)];
        edges.dedup();
        edges
            .into_iter()
            .filter(|piece| pieces.contains(piece))
            .filter_map(|piece| {
                let span = torrent
                    .spans_of_piece(piece)
                    .into_iter()
                    .find(|span| span.file == file)?;
                let store = self.place(torrent, piece, &span)?;
                Some(StoredSpan {
                    piece,
                    store,
                    file: span.range,
                })
            })
            .collect()
    }

    /// Gives the shared piece of rank `rank` slot `slot`, which no other
    /// piece may hold.
    fn hold(&mut self, rank: usize, slot: u32) -> Result<(), DamagedHeader> {
        let taken = self.is_taken.get_mut(slot as usize).ok_or(DamagedHeader)?;
        if std::mem::replace(taken, true) {
            return Err(DamagedHeader);
        }
        self.slots[rank] = Some(slot);
        while self.is_taken.get(self.next_free as usize) == Some(&true) {
            self.next_free += 1;
        }
        Ok(())
    }
}

/// A header entry: 0 for no slot, else the slot plus one.
fn entry(slot: Option<u32>) -> [u8; 4] {
    slot.map_or(0, |slot| slot + 1).to_le_bytes()
}

fn to_bytes(count: usize) -> Result<[u8; 4], DamagedHeader> {
    u32::try_from(count)
        .map(u32::to_le_bytes)
        .map_err(|_| DamagedHeader)
}
