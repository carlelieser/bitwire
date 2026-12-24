//! What the checks compare against: the fixture's bytes, and what a
//! session left on disk.

use bw_core::path::PartHandle;
use bw_core::ports::StoragePort as _;
use bw_core::torrent::{PartStoreLayout, PieceSet};

use super::Trial;

impl Trial<'_> {
    /// The bytes of file `file`; empty for one that is not written.
    pub(super) fn content(&self, file: usize) -> &[u8] {
        let files = self.suite.torrent().files();
        if !files[file].is_written() {
            return &[];
        }
        let index = files[..file].iter().filter(|file| file.is_written()).count();
        &self.suite.fixture.contents[index]
    }

    /// The bytes piece `piece` holds; padding is zeros.
    pub(super) fn expected_piece(&self, piece: u32) -> Vec<u8> {
        let torrent = self.suite.torrent();
        let start = u64::from(piece) * torrent.piece_length();
        let mut bytes = vec![0; to_index(torrent.piece_size(u64::from(piece)))];
        for span in torrent.spans_of_piece(u64::from(piece)) {
            let at = to_index(torrent.files()[span.file].offset + span.range.start - start);
            let range = to_index(span.range.start)..to_index(span.range.end);
            bytes[at..at + range.len()].copy_from_slice(&self.content(span.file)[range]);
        }
        bytes
    }

    /// The bytes of `piece` as the parts and the part store hold them.
    pub(super) async fn piece_on_disk(
        &self,
        parts: &[Option<PartHandle>],
        store: Option<PartHandle>,
        piece: u32,
    ) -> Vec<u8> {
        let torrent = self.suite.torrent();
        let layout = PartStoreLayout::of(torrent);
        let start = u64::from(piece) * torrent.piece_length();
        let mut bytes = vec![0; to_index(torrent.piece_size(u64::from(piece)))];
        for span in torrent.spans_of_piece(u64::from(piece)) {
            let (part, range) = match parts[span.file] {
                Some(part) => (part, span.range.clone()),
                None => {
                    let placed = layout.place(torrent, u64::from(piece), &span);
                    (
                        store.expect("a part store"),
                        placed.expect("a slot for a shared piece"),
                    )
                }
            };
            let read = self.storage.read_at(&part, range).await;
            let read = read.unwrap_or_else(|error| panic!("piece {piece} is not on disk: {error}"));
            let at = to_index(torrent.files()[span.file].offset + span.range.start - start);
            bytes[at..at + read.len()].copy_from_slice(&read);
        }
        bytes
    }

    /// The pieces holding a byte of a file that has a part.
    pub(super) fn wanted(&self, parts: &[Option<PartHandle>]) -> PieceSet {
        let mut wanted = PieceSet::empty(self.suite.piece_count());
        for (file, part) in parts.iter().enumerate() {
            if part.is_none() {
                continue;
            }
            for piece in self.suite.torrent().pieces_of_file(file) {
                wanted.insert(u32::try_from(piece).expect("bounded piece count"));
            }
        }
        wanted
    }

    /// Every write landed inside a part the session was given: within its
    /// file's bytes, or in the part store within a slot span of a file
    /// that has no part.
    pub(super) fn check_writes(&self, parts: &[Option<PartHandle>], store: Option<PartHandle>) {
        let torrent = self.suite.torrent();
        let allowed = self.store_spans(parts);
        for (part, range) in self.storage.writes() {
            if let Some(file) = parts.iter().position(|given| *given == Some(part)) {
                assert!(
                    range.end <= torrent.files()[file].size,
                    "a write past file {file}'s end"
                );
                continue;
            }
            assert_eq!(Some(part), store, "a write to a part the session was not given");
            let is_inside = allowed
                .iter()
                .any(|span| span.start <= range.start && range.end <= span.end);
            assert!(
                is_inside,
                "a write to the part store outside a skipped file's bytes"
            );
        }
    }

    fn store_spans(&self, parts: &[Option<PartHandle>]) -> Vec<std::ops::Range<u64>> {
        let torrent = self.suite.torrent();
        let layout = PartStoreLayout::of(torrent);
        let skipped = (0..parts.len()).filter(|&file| parts[file].is_none());
        skipped
            .flat_map(|file| layout.spans_of_file(torrent, file))
            .map(|span| span.store)
            .collect()
    }
}

/// The pieces of `set`, as a list.
pub(super) fn pieces(set: &PieceSet) -> Vec<u32> {
    set.iter().collect()
}

pub(super) fn to_index(offset: u64) -> usize {
    usize::try_from(offset).expect("in-memory offsets fit in usize")
}
