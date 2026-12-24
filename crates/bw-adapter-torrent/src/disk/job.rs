//! What libtorrent asks of a torrent's storage, and what it is told back.
//! Every job carries the id libtorrent's side gave it, so its completion
//! finds the handler waiting for it.

use bw_core::ports::StorageError;
use bytes::Bytes;

/// One request, in piece coordinates as libtorrent sends them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DiskJob {
    Read {
        id: u64,
        piece: u32,
        offset: u32,
        len: u32,
    },
    Write {
        id: u64,
        piece: u32,
        offset: u32,
        data: Bytes,
    },
    /// The piece's SHA-1 when `is_v1`, and the SHA-256 of its first
    /// `v2_blocks` 16 KiB blocks.
    Hash {
        id: u64,
        piece: u32,
        is_v1: bool,
        v2_blocks: u32,
    },
    /// The SHA-256 of the 16 KiB block of `piece` at `offset`.
    BlockHash { id: u64, piece: u32, offset: u32 },
    /// Done once every job before it is; with `is_flushing`, after the
    /// torrent's parts are flushed too.
    Fence { id: u64, is_flushing: bool },
}

/// The two hashes libtorrent checks a piece with.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PieceHashes {
    pub v1: Option<[u8; 20]>,
    pub v2: Vec<[u8; 32]>,
}

/// A job's outcome.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DiskDone {
    Read {
        id: u64,
        result: Result<Bytes, StorageError>,
    },
    Write {
        id: u64,
        result: Result<(), StorageError>,
    },
    Hash {
        id: u64,
        result: Result<PieceHashes, StorageError>,
    },
    BlockHash {
        id: u64,
        result: Result<[u8; 32], StorageError>,
    },
    /// A flushing fence fails with the first part that could not flush.
    Fence {
        id: u64,
        result: Result<(), StorageError>,
    },
    /// A job never run, because its worker stopped or it was refused: no
    /// fault of the storage.
    Stopped(DiskJob),
}

/// Where outcomes go: back to libtorrent's network thread. Called from the
/// worker's task; it must not block.
pub trait Completions: Send + Sync + 'static {
    fn complete(&self, done: DiskDone);
}
