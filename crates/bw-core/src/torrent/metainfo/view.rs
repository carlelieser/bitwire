//! What a checked torrent says.

use std::fmt;

use bytes::Bytes;

use super::{Metainfo, TorrentFile};
use crate::torrent::info_hash::{InfoHashes, TorrentVersion};
use crate::torrent::layout::Folders;

impl Metainfo {
    pub fn info_hashes(&self) -> InfoHashes {
        self.info_hashes
    }

    pub fn version(&self) -> TorrentVersion {
        self.info_hashes.version()
    }

    /// The torrent's name, cleaned as a file name is.
    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn piece_length(&self) -> u64 {
        self.piece_length
    }

    pub fn piece_count(&self) -> u64 {
        self.piece_count
    }

    pub fn files(&self) -> &[TorrentFile] {
        &self.files
    }

    /// The folders the files go in, below the job's folder.
    pub fn folders(&self) -> &Folders {
        &self.folders
    }

    /// The components of file `file`'s path below the job's folder, the
    /// first the torrent's name; empty for a file that is never written.
    pub fn path(&self, file: usize) -> Vec<&str> {
        let place = self.files.get(file).and_then(|file| file.place.as_ref());
        place.map_or_else(Vec::new, |place| self.folders.path(place))
    }

    /// The bytes of the files that are written.
    pub fn total_size(&self) -> u64 {
        self.files
            .iter()
            .filter(|file| file.is_written())
            .map(|file| file.size)
            .sum()
    }

    /// BEP 27: peers come from its trackers only, never DHT, PEX, or LSD.
    pub fn is_private(&self) -> bool {
        self.is_private
    }

    /// The info dictionary, byte for byte as it was sent and hashed.
    pub fn info_bytes(&self) -> &Bytes {
        &self.info
    }

    /// The SHA-1 of each piece, 20 bytes apiece in piece order; `None` in a
    /// v2 torrent.
    pub fn v1_piece_hashes(&self) -> Option<&[u8]> {
        self.v1_pieces.clone().map(|range| &self.info[range])
    }

    /// The v2 piece layer of file `file`, one SHA-256 per piece, when the
    /// `.torrent` gave one: a file larger than a piece has one, unless the
    /// info dictionary came from peers.
    pub fn piece_layer(&self, file: usize) -> Option<&Bytes> {
        self.piece_layers.get(&file)
    }
}

/// Names the torrent and its shape, never its bytes.
impl fmt::Debug for Metainfo {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Metainfo")
            .field("info_hashes", &self.info_hashes)
            .field("name", &self.name)
            .field("piece_length", &self.piece_length)
            .field("piece_count", &self.piece_count)
            .field("files", &self.files.len())
            .field("is_private", &self.is_private)
            .finish_non_exhaustive()
    }
}
