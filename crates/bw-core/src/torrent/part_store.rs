//! The part store (ARCHITECTURE §6.3, "Part store"): one part of the job,
//! owned by the core, that holds the bytes of written files without a
//! part (skipped ones) when a piece they share with a file that has a part
//! is fetched. A piece is verified only when all of its bytes are on disk,
//! so it can be seeded, and a file selected later takes its edge bytes
//! from the store instead of keeping zeros.
//!
//! The store has one slot of a piece's length for each piece that holds
//! bytes of two or more written files, in piece order; within a slot a
//! byte sits where it sits in its piece. The layout depends on the torrent
//! alone, never on which files are selected.

use std::ops::Range;

use super::metainfo::Metainfo;
use super::pieces::FileSpan;

/// Where the part store of one torrent keeps each byte.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PartStoreLayout {
    /// The pieces two or more written files share, ascending.
    shared: Vec<u64>,
    piece_length: u64,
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

impl PartStoreLayout {
    pub fn of(torrent: &Metainfo) -> Self {
        let piece_length = torrent.piece_length();
        let mut shared: Vec<u64> = Vec::new();
        let mut last_piece_of_previous: Option<u64> = None;
        let written = torrent
            .files()
            .iter()
            .filter(|file| file.is_written() && file.size > 0);
        for file in written {
            let first = file.offset / piece_length;
            if last_piece_of_previous == Some(first) && shared.last() != Some(&first) {
                shared.push(first);
            }
            last_piece_of_previous = Some((file.offset + file.size - 1) / piece_length);
        }
        Self { shared, piece_length }
    }

    /// How many bytes the store spans once every slot is written.
    pub fn len(&self) -> u64 {
        self.shared.len() as u64 * self.piece_length
    }

    /// Whether no piece needs the store.
    pub fn is_empty(&self) -> bool {
        self.shared.is_empty()
    }

    /// Where piece `piece`'s slot starts; `None` for a piece that holds
    /// bytes of one written file at most, which never needs the store.
    pub fn slot(&self, piece: u64) -> Option<u64> {
        let rank = self.shared.binary_search(&piece).ok()?;
        Some(rank as u64 * self.piece_length)
    }

    /// Where in the store the bytes of `span`, one span of piece `piece`
    /// in `torrent`, go; `None` when the piece has no slot.
    pub fn place(&self, torrent: &Metainfo, piece: u64, span: &FileSpan) -> Option<Range<u64>> {
        let slot = self.slot(piece)?;
        let file = torrent.files().get(span.file)?;
        let within = file.offset + span.range.start - piece * self.piece_length;
        let start = slot + within;
        Some(start..start + (span.range.end - span.range.start))
    }

    /// The bytes of file `file` the store holds, one span per shared piece
    /// of the file: what the core moves into the file's part when the file
    /// is selected after those pieces were verified.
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
