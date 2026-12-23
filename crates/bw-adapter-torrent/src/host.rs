//! What libtorrent's network thread calls in Rust: the disk jobs of each
//! torrent, forwarded to its worker (`disk::worker`), and the alert wake-up.
//! Every method only queues work and returns, and none panics, since a
//! panic here would abort the process.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use bw_core::ports::{StorageError, StorageErrorKind, StoragePort};
use bytes::Bytes;
use cxx::SharedPtr;
use tokio::runtime::Handle;
use tokio::sync::Notify;
use tokio::task::JoinHandle;

use crate::disk::{self, Completions, DiskDone, DiskJob, DiskQueue, Layout};
use crate::ffi::{DiskCore, DiskErrorCode, DiskRequest, HashDone, ReadDone, WriteDone};

/// The 20 bytes libtorrent names a torrent's storage by: its v2 hash cut
/// to 20 bytes, or its v1 hash when it has no v2.
pub type StorageKey = [u8; 20];

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    // A panic while holding one of these locks leaves no half-done change,
    // so the data is still sound.
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// One torrent's disk, from before libtorrent opens its storage until the
/// session leaves.
pub struct TorrentDisk {
    /// `None` while only the metadata is fetched: every job then fails.
    layout: Option<Layout>,
    storage: Arc<dyn StoragePort>,
    failure: Mutex<Option<StorageError>>,
    io: Mutex<Io>,
    wake: Arc<Notify>,
}

#[derive(Default)]
struct Io {
    queue: Option<DiskQueue>,
    worker: Option<JoinHandle<()>>,
    completions: Option<Arc<Forward>>,
    /// Reads wait here while uploading is off: no byte is sent for them.
    held: Option<Vec<DiskJob>>,
}

impl Io {
    /// Lets the worker go; reads still held complete as failures, as
    /// libtorrent waits for every job before its session can end.
    fn stop(&mut self) {
        self.queue = None;
        let held = self.held.take().unwrap_or_default();
        if let Some(completions) = &self.completions {
            for job in held {
                completions.complete(disk::stopped(job));
            }
        }
    }
}

impl Drop for Io {
    fn drop(&mut self) {
        self.stop();
    }
}

impl TorrentDisk {
    pub fn new(layout: Option<Layout>, storage: Arc<dyn StoragePort>, wake: Arc<Notify>) -> Self {
        Self {
            layout,
            storage,
            failure: Mutex::new(None),
            io: Mutex::new(Io::default()),
            wake,
        }
    }

    /// The first write or read that failed, which stopped the torrent.
    pub fn failure(&self) -> Option<StorageError> {
        lock(&self.failure).clone()
    }

    /// Whether reads for peers are served; when off they wait.
    pub fn set_uploading(&self, is_on: bool) {
        let mut io = lock(&self.io);
        if !is_on {
            io.held.get_or_insert_with(Vec::new);
            return;
        }
        let held = io.held.take().unwrap_or_default();
        if let Some(queue) = &io.queue {
            for job in held {
                queue.submit(job);
            }
        }
    }

    /// Lets the worker go, and waits until its jobs are done and its parts
    /// flushed.
    pub async fn close(&self) {
        let worker = {
            let mut io = lock(&self.io);
            io.stop();
            io.worker.take()
        };
        if let Some(worker) = worker {
            // A worker that panicked has nothing left to finish.
            let _ = worker.await;
        }
    }

    fn submit(&self, job: DiskJob) -> bool {
        let mut io = lock(&self.io);
        if let (DiskJob::Read { .. }, Some(held)) = (&job, io.held.as_mut()) {
            held.push(job);
            return true;
        }
        io.queue.as_ref().is_some_and(|queue| queue.submit(job))
    }

    fn failed(&self, error: &StorageError) {
        let mut failure = lock(&self.failure);
        if failure.is_none() {
            *failure = Some(error.clone());
        }
        drop(failure);
        self.wake.notify_one();
    }
}

/// Shared by the session's `Host` and the adapter.
pub struct HostState {
    runtime: Handle,
    wake: Arc<Notify>,
    core: Mutex<Option<SharedPtr<DiskCore>>>,
    expected: Mutex<HashMap<StorageKey, Arc<TorrentDisk>>>,
    attached: Mutex<HashMap<u32, Arc<TorrentDisk>>>,
}

impl HostState {
    pub fn new(runtime: Handle, wake: Arc<Notify>) -> Arc<Self> {
        Arc::new(Self {
            runtime,
            wake,
            core: Mutex::new(None),
            expected: Mutex::new(HashMap::new()),
            attached: Mutex::new(HashMap::new()),
        })
    }

    /// The storage libtorrent will open as `key` is `disk`.
    pub fn expect(&self, key: StorageKey, disk: Arc<TorrentDisk>) {
        lock(&self.expected).insert(key, disk);
    }

    pub fn forget(&self, key: &StorageKey) {
        lock(&self.expected).remove(key);
    }

    fn storage(&self, storage: u32) -> Option<Arc<TorrentDisk>> {
        lock(&self.attached).get(&storage).cloned()
    }
}

/// What the C++ side holds: the network thread's way into Rust.
pub struct Host(pub Arc<HostState>);

impl Host {
    pub fn bind_disk(&self, core: SharedPtr<DiskCore>) {
        *lock(&self.0.core) = Some(core);
    }

    pub fn attach(&self, storage: u32, info_hash: &[u8]) -> bool {
        let Ok(key) = StorageKey::try_from(info_hash) else {
            return false;
        };
        let Some(disk) = lock(&self.0.expected).get(&key).cloned() else {
            return false;
        };
        let core = lock(&self.0.core).clone();
        if let (Some(layout), Some(core)) = (disk.layout.clone(), core) {
            let completions = Arc::new(Forward {
                core,
                disk: Arc::downgrade(&disk),
            });
            let storage = Arc::clone(&disk.storage);
            let (queue, worker) = disk::worker(layout, storage, completions.clone());
            let worker = self.0.runtime.spawn(worker);
            let mut io = lock(&disk.io);
            io.queue = Some(queue);
            io.worker = Some(worker);
            io.completions = Some(completions);
        }
        lock(&self.0.attached).insert(storage, disk);
        true
    }

    pub fn detach(&self, storage: u32) {
        if let Some(disk) = lock(&self.0.attached).remove(&storage) {
            lock(&disk.io).stop();
        }
    }

    pub fn read(&self, storage: u32, job: DiskRequest) -> bool {
        self.submit(
            storage,
            DiskJob::Read {
                id: job.id,
                piece: job.piece,
                offset: job.offset,
                len: job.len,
            },
        )
    }

    pub fn write(&self, storage: u32, job: DiskRequest, data: &[u8]) -> bool {
        self.submit(
            storage,
            DiskJob::Write {
                id: job.id,
                piece: job.piece,
                offset: job.offset,
                data: Bytes::copy_from_slice(data),
            },
        )
    }

    pub fn hash(&self, storage: u32, job: DiskRequest) -> bool {
        self.submit(
            storage,
            DiskJob::Hash {
                id: job.id,
                piece: job.piece,
                is_v1: job.is_v1_hash,
                v2_blocks: job.len,
            },
        )
    }

    pub fn block_hash(&self, storage: u32, job: DiskRequest) -> bool {
        self.submit(
            storage,
            DiskJob::BlockHash {
                id: job.id,
                piece: job.piece,
                offset: job.offset,
            },
        )
    }

    pub fn fence(&self, storage: u32, job: DiskRequest) -> bool {
        self.submit(
            storage,
            DiskJob::Fence {
                id: job.id,
                is_flushing: job.is_flushing,
            },
        )
    }

    pub fn wake(&self) {
        self.0.wake.notify_one();
    }

    fn submit(&self, storage: u32, job: DiskJob) -> bool {
        self.0.storage(storage).is_some_and(|disk| disk.submit(job))
    }
}

/// Hands a worker's results back to libtorrent, and keeps the first
/// storage failure for the session to report as the core's own error.
struct Forward {
    core: SharedPtr<DiskCore>,
    disk: std::sync::Weak<TorrentDisk>,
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
            DiskDone::Fence { id, .. } => self.core.complete_fence(id),
        }
    }
}
