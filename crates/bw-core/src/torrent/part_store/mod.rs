//! Holds skipped files' bytes in pieces shared with selected files, so those pieces can be verified
//! and seeded. The header names a slot before any byte enters it, so the store grows only with the
//! pieces written.

mod damage;
mod header;
mod slots;

pub use damage::DamagedHeader;
pub use slots::{HeaderWrite, Naming, SlotTable, StoredSpan, Taken};

use super::limits::{MAX_FILES, MAX_PIECE_LENGTH, MAX_PIECES};
use super::metainfo::Metainfo;
use super::selection::FilePriority;
use header::{HEADER_ENTRY, HEADER_PREFIX};

// Shared pieces are fewer than files, so every offset in the store fits
// in a u64, and every count and piece index in a u32.
const _: () = assert!((MAX_FILES as u64) * (MAX_PIECE_LENGTH + HEADER_ENTRY) + HEADER_PREFIX < u64::MAX);
const _: () = assert!(MAX_FILES < u32::MAX as usize);
const _: () = assert!(MAX_PIECES < u32::MAX as u64);

/// The torrent decides it, never the selection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PartStoreLayout {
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

    pub fn is_empty(&self) -> bool {
        self.shared.is_empty()
    }

    pub fn header_len(&self) -> u64 {
        HEADER_PREFIX + HEADER_ENTRY * self.shared.len() as u64
    }

    /// Slots are never given back, so after the selection changes the store can be larger: this
    /// only bounds growth.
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

    pub fn is_shared(&self, piece: u64) -> bool {
        self.shared.binary_search(&piece).is_ok()
    }

    fn slot_start(&self, slot: usize) -> u64 {
        self.header_len() + slot as u64 * self.piece_length
    }
}
