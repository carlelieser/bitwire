//! A worker's results, handed back to libtorrent.

use bw_core::ports::{StorageError, StorageErrorKind};
use cxx::SharedPtr;

use super::TorrentDisk;
use crate::disk::{Completions, DiskDone, DiskJob};
use crate::ffi::{DiskCore, DiskErrorCode, HashDone, ReadDone, WriteDone};

/// Hands a worker's results back to libtorrent, and keeps the first
/// storage failure for the session to report as the core's own error.
pub(super) struct Forward {
    pub(super) core: SharedPtr<DiskCore>,
    pub(super) disk: std::sync::Weak<TorrentDisk>,
}

impl Forward {
    fn code<T>(&self, result: &Result<T, StorageError>) -> DiskErrorCode {
        let Err(error) = result else {
            return DiskErrorCode::None;
        };
        if let Some(disk) = self.disk.upgrade() {
            disk.failed(error);
        }
        match error.kind {
            StorageErrorKind::NoSpace => DiskErrorCode::NoSpace,
            StorageErrorKind::PermissionDenied => DiskErrorCode::PermissionDenied,
            StorageErrorKind::NotFound | StorageErrorKind::UnknownPart => DiskErrorCode::NotFound,
            _ => DiskErrorCode::Other,
        }
    }

    /// A job never run completes as libtorrent's own aborted jobs do, and
    /// is no storage failure.
    fn stopped(&self, job: DiskJob) {
        let error = DiskErrorCode::Stopped;
        let (v1, v2, data) = (Vec::new(), Vec::new(), Vec::new());
        match job {
            DiskJob::Read { id, .. } => self.core.complete_read(&ReadDone { id, data, error }),
            DiskJob::Write { id, .. } => self.core.complete_write(&WriteDone { id, error }),
            DiskJob::Hash { id, .. } => self.core.complete_hash(&HashDone { id, v1, v2, error }),
            DiskJob::BlockHash { id, .. } => {
                self.core.complete_block_hash(&HashDone { id, v1, v2, error });
            }
            DiskJob::Fence { id, .. } => self.core.complete_fence(id),
        }
    }
}

impl Completions for Forward {
    fn complete(&self, done: DiskDone) {
        match done {
            DiskDone::Read { id, result } => {
                let error = self.code(&result);
                let data = result.map(|bytes| bytes.to_vec()).unwrap_or_default();
                self.core.complete_read(&ReadDone { id, data, error });
            }
            DiskDone::Write { id, result } => {
                let error = self.code(&result);
                self.core.complete_write(&WriteDone { id, error });
            }
            DiskDone::Hash { id, result } => {
                let error = self.code(&result);
                let hashes = result.unwrap_or_default();
                let v1 = hashes.v1.map(|v1| v1.to_vec()).unwrap_or_default();
                let v2 = hashes.v2.concat();
                self.core.complete_hash(&HashDone { id, v1, v2, error });
            }
            DiskDone::BlockHash { id, result } => {
                let error = self.code(&result);
                let v2 = result.map(|hash| hash.to_vec()).unwrap_or_default();
                let v1 = Vec::new();
                self.core.complete_block_hash(&HashDone { id, v1, v2, error });
            }
            DiskDone::Fence { id, result } => {
                // libtorrent's fences take no error: a flush that failed is
                // the torrent's storage failure.
                self.code(&result);
                self.core.complete_fence(id);
            }
            DiskDone::Stopped(job) => self.stopped(job),
        }
    }
}
