//! Between pieces and files: which bytes of which files a verified piece
//! covers, so it merges into those files' segment maps
//! (ARCHITECTURE §6.3, "Progress").

use std::ops::Range;

use super::metainfo::Metainfo;

/// Bytes of one file that a piece covers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileSpan {
    /// The file's index in the torrent's order.
    pub file: usize,
    /// Offsets within the file.
    pub range: Range<u64>,
}

impl Metainfo {
    /// The pieces holding a byte of file `file`; empty for an empty file
    /// or an index past the last.
    pub fn pieces_of_file(&self, file: usize) -> Range<u64> {
        let Some(file) = self.files().get(file) else {
            return 0..0;
        };
        if file.size == 0 {
            return 0..0;
        }
        let first = file.offset / self.piece_length();
        let end = (file.offset + file.size).div_ceil(self.piece_length());
        first..end
    }

    /// The bytes of written files that piece `piece` covers, in file order.
    pub fn spans_of_piece(&self, piece: u64) -> Vec<FileSpan> {
        if piece >= self.piece_count() {
            return Vec::new();
        }
        let start = piece * self.piece_length();
        let end = start + self.piece_length();
        let files = self.files();
        let first = files.partition_point(|file| file.offset + file.size <= start);
        files[first..]
            .iter()
            .enumerate()
            .take_while(|(_, file)| file.offset < end)
            .filter(|(_, file)| file.is_written() && file.size > 0)
            .map(|(index, file)| FileSpan {
                file: first + index,
                range: start.max(file.offset) - file.offset..end.min(file.offset + file.size) - file.offset,
            })
            .collect()
    }

    /// How many bytes of the torrent's files piece `piece` holds; the last
    /// piece, and in v2 a file's last piece, holds fewer.
    pub fn piece_size(&self, piece: u64) -> u64 {
        let start = piece.saturating_mul(self.piece_length());
        let end = start.saturating_add(self.piece_length());
        let files = self.files();
        let first = files.partition_point(|file| file.offset + file.size <= start);
        files[first..]
            .iter()
            .take_while(|file| file.offset < end)
            .map(|file| end.min(file.offset + file.size) - start.max(file.offset))
            .sum()
    }
}
