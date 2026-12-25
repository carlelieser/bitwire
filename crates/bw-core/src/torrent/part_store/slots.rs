use std::collections::HashMap;
use std::ops::Range;

use super::super::metainfo::Metainfo;
use super::super::pieces::FileSpan;
use super::header::{self, COUNT_AT, HEADER_ENTRY, HEADER_PREFIX};
use super::{DamagedHeader, PartStoreLayout};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SlotTable {
    layout: PartStoreLayout,
    slots: Vec<u64>,
    by_piece: HashMap<u64, usize>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredSpan {
    pub piece: u64,
    pub store: Range<u64>,
    pub file: Range<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HeaderWrite {
    pub offset: u64,
    pub bytes: [u8; 4],
}

/// The entry, flushed, then the count, flushed, before any byte of the piece enters the slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Naming {
    pub entry: HeaderWrite,
    pub count: HeaderWrite,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Taken {
    pub start: u64,
    pub naming: Option<Naming>,
}

impl SlotTable {
    pub fn new(layout: PartStoreLayout) -> Self {
        Self {
            layout,
            slots: Vec::new(),
            by_piece: HashMap::new(),
        }
    }

    /// A header is refused whole if any part of it does not fit, never read in part.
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

    pub fn header(&self) -> Vec<u8> {
        header::write(&self.slots)
    }

    pub fn layout(&self) -> &PartStoreLayout {
        &self.layout
    }

    pub fn slot(&self, piece: u64) -> Option<u64> {
        let slot = *self.by_piece.get(&piece)?;
        Some(self.layout.slot_start(slot))
    }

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

    pub fn taken(&self) -> usize {
        self.by_piece.len()
    }

    pub fn place(&self, torrent: &Metainfo, piece: u64, span: &FileSpan) -> Option<Range<u64>> {
        let slot = self.slot(piece)?;
        let file = torrent.files().get(span.file)?;
        let within = file.offset + span.range.start - piece * self.layout.piece_length;
        let start = slot + within;
        Some(start..start + (span.range.end - span.range.start))
    }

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
