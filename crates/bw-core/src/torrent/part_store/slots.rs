//! The part store's slot table: which piece each slot holds, as the header
//! names it, and the slots taken since it was read.

use std::collections::HashMap;
use std::ops::Range;

use super::super::metainfo::Metainfo;
use super::super::pieces::FileSpan;
use super::header::{self, COUNT_AT, HEADER_ENTRY, HEADER_PREFIX};
use super::{DamagedHeader, PartStoreLayout};

/// The slots of one torrent's part store.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SlotTable {
    layout: PartStoreLayout,
    /// The piece each slot holds, lowest slot first.
    slots: Vec<u64>,
    /// The slot of each piece that holds one.
    by_piece: HashMap<u64, usize>,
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

/// Bytes of the header to write at an offset of the store.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HeaderWrite {
    pub offset: u64,
    pub bytes: [u8; 4],
}

/// The writes that name a slot: its entry, flushed, then the count that
/// takes the entry in, flushed, before any byte of its piece enters it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Naming {
    pub entry: HeaderWrite,
    pub count: HeaderWrite,
}

/// A piece's slot, as [`SlotTable::take`] gives it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Taken {
    /// Where the slot starts in the store.
    pub start: u64,
    /// The writes naming the slot, when the piece took it now; `None` when
    /// it held the slot already, named before.
    pub naming: Option<Naming>,
}

impl SlotTable {
    /// The table of a store no piece was written to.
    pub fn new(layout: PartStoreLayout) -> Self {
        Self {
            layout,
            slots: Vec::new(),
            by_piece: HashMap::new(),
        }
    }

    /// The slots a store names: `head` is its first bytes, up to the
    /// header's room, and `size` how many it holds. `None` when it holds
    /// fewer bytes than the header's prefix; a header that is there is
    /// refused whole if any part of it does not fit, never read in part.
    pub fn read(layout: PartStoreLayout, head: &[u8], size: u64) -> Result<Option<Self>, DamagedHeader> {
        let Some(pieces) = header::parse(&layout, head, size)? else {
            return Ok(None);
        };
        let mut table = Self::new(layout);
        for piece in pieces {
            if !table.layout.is_shared(piece) {
                return Err(DamagedHeader::NotShared(piece));
            }
            if table.by_piece.contains_key(&piece) {
                return Err(DamagedHeader::Twice(piece));
            }
            table.push(piece);
        }
        Ok(Some(table))
    }

    /// The whole header naming every slot: what a new store starts with,
    /// as no slot is named in it.
    pub fn header(&self) -> Vec<u8> {
        header::write(&self.slots)
    }

    pub fn layout(&self) -> &PartStoreLayout {
        &self.layout
    }

    /// Where piece `piece`'s slot starts, once it has one.
    pub fn slot(&self, piece: u64) -> Option<u64> {
        let slot = *self.by_piece.get(&piece)?;
        Some(self.layout.slot_start(slot))
    }

    /// Piece `piece`'s slot, taking and naming the next one when it has
    /// none, whatever other pieces hold; `None` for a piece that holds
    /// bytes of one written file at most, which never needs the store.
    pub fn take(&mut self, piece: u64) -> Option<Taken> {
        if !self.layout.is_shared(piece) {
            return None;
        }
        let is_new = !self.by_piece.contains_key(&piece);
        if is_new {
            self.push(piece);
        }
        Some(Taken {
            start: self.slot(piece)?,
            naming: self.named_by(piece).filter(|_| is_new),
        })
    }

    /// The writes that name piece `piece`'s slot, once it has one.
    pub fn named_by(&self, piece: u64) -> Option<Naming> {
        let slot = *self.by_piece.get(&piece)?;
        let count = u32::try_from(slot + 1).expect("fewer slots than files");
        Some(Naming {
            entry: HeaderWrite {
                offset: HEADER_PREFIX + HEADER_ENTRY * slot as u64,
                bytes: header::entry(piece),
            },
            count: HeaderWrite {
                offset: COUNT_AT,
                bytes: count.to_le_bytes(),
            },
        })
    }

    fn push(&mut self, piece: u64) {
        self.by_piece.insert(piece, self.slots.len());
        self.slots.push(piece);
    }

    /// How many slots pieces hold.
    pub fn taken(&self) -> usize {
        self.by_piece.len()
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
}
