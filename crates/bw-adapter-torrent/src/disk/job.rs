//! Every job carries the id libtorrent's side gave it, so its completion
//! finds the handler waiting for it.

use bw_core::ports::StorageError;
use bytes::Bytes;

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
    Hash {
        id: u64,
        piece: u32,
        is_v1: bool,
        v2_blocks: u32,
    },
    BlockHash {
        id: u64,
        piece: u32,
        offset: u32,
    },
    Fence {
        id: u64,
        is_flushing: bool,
    },
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PieceHashes {
    pub v1: Option<[u8; 20]>,
    pub v2: Vec<[u8; 32]>,
}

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
    Fence {
        id: u64,
        result: Result<(), StorageError>,
    },
    Stopped(DiskJob),
}

/// Called from the worker's task; it must not block.
pub trait Completions: Send + Sync + 'static {
    fn complete(&self, done: DiskDone);
}
