//! The part store (ARCHITECTURE §6.3, "Part store"): one part of the job,
//! owned by the core, that holds the bytes of written files without a
//! part (skipped ones) when a piece they share with a file that has a part
//! is fetched. A piece is verified only when all of its bytes are on disk,
//! so it can be seeded, and a file selected later takes its edge bytes
//! from the store instead of keeping zeros.
//!
//! The store starts with a header, then holds slots of a piece's length.
//! Each piece that holds bytes of two or more written files may take one,
//! the lowest free slot, when it is first written; the header names the
//! slots in order, each once its bytes are flushed. Within a slot a byte
//! sits where it sits in its piece. So the store grows only with the
//! pieces written to it, and a slot the header does not name is free.

mod damage;
mod header;
mod slots;

pub use damage::DamagedHeader;
pub use slots::{HeaderWrite, Naming, SlotTable, StoredSpan};

use super::limits::{MAX_FILES, MAX_PIECE_LENGTH, MAX_PIECES};
use super::metainfo::Metainfo;
use super::selection::FilePriority;
use header::{HEADER_ENTRY, HEADER_PREFIX};

// Shared pieces are fewer than files, so every offset in the store fits
// in a u64, and every count and piece index in a u32.
const _: () = assert!((MAX_FILES as u64) * (MAX_PIECE_LENGTH + HEADER_ENTRY) + HEADER_PREFIX < u64::MAX);
const _: () = assert!(MAX_FILES < u32::MAX as usize);
const _: () = assert!(MAX_PIECES < u32::MAX as u64);

/// Which pieces of one torrent may need the part store, and how much room
/// its header has: the torrent decides both, never which files are
/// selected.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PartStoreLayout {
    /// The pieces two or more written files share, ascending.
    shared: Vec<u64>,
    piece_length: u64,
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

    /// Whether no piece needs the store.
    pub fn is_empty(&self) -> bool {
        self.shared.is_empty()
    }

    /// The room the header has at the start of the store, enough to name a
    /// slot for every shared piece; the slots start after it.
    pub fn header_len(&self) -> u64 {
        HEADER_PREFIX + HEADER_ENTRY * self.shared.len() as u64
    }

    /// How much the store may grow while `priorities` hold: its header and
    /// a slot for each piece that a selected file shares with a written
    /// file that is not selected. The free-space check counts it beside the
    /// selected bytes. Slots are never given back, so after the selection
    /// changes the store can be larger than this; it only bounds growth.
    pub fn bound(&self, torrent: &Metainfo, priorities: &[FilePriority]) -> u64 {
        let is_selected = |file: usize| {
            priorities
                .get(file)
                .is_some_and(|priority| priority.is_selected())
        };
        let needs_slot = |piece: &&u64| {
            let spans = torrent.spans_of_piece(**piece);
            let has_selected = spans.iter().any(|span| is_selected(span.file));
            let has_left_out = spans.iter().any(|span| !is_selected(span.file));
            has_selected && has_left_out
        };
        let slots = self.shared.iter().filter(needs_slot).count() as u64;
        self.header_len() + slots * self.piece_length
    }

    /// Whether piece `piece` holds bytes of two or more written files, so
    /// it may take a slot.
    pub fn is_shared(&self, piece: u64) -> bool {
        self.shared.binary_search(&piece).is_ok()
    }

    /// Where slot `slot` starts in the store.
    fn slot_start(&self, slot: usize) -> u64 {
        self.header_len() + slot as u64 * self.piece_length
    }
}
