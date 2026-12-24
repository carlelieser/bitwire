//! What libtorrent's network thread calls in Rust: the disk jobs of each
//! torrent, forwarded to its worker (`disk::worker`), and the alert wake-up.
//! Every method only queues work and returns, and none panics, since a
//! panic here would abort the process.

mod disk;
mod forward;

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use bytes::Bytes;
use cxx::SharedPtr;
use tokio::runtime::Handle;
use tokio::sync::Notify;

pub use disk::TorrentDisk;

use crate::disk::{DiskJob, worker};
use crate::ffi::{DiskCore, DiskRequest};
use forward::Forward;

/// The 20 bytes libtorrent names a torrent's storage by: its v2 hash cut
/// to 20 bytes, or its v1 hash when it has no v2.
pub type StorageKey = [u8; 20];

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    // A panic while holding one of these locks leaves no half-done change,
    // so the data is still sound.
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A storage that opened for a torrent added by its info hashes.
pub struct Fetched {
    pub key: StorageKey,
    pub disk: Arc<TorrentDisk>,
}

/// Shared by the session's `Host` and the adapter.
pub struct HostState {
    runtime: Handle,
    wake: Arc<Notify>,
    core: Mutex<Option<SharedPtr<DiskCore>>>,
    expected: Mutex<HashMap<StorageKey, Arc<TorrentDisk>>>,
    attached: Mutex<HashMap<u32, Arc<TorrentDisk>>>,
    /// The disks of torrents added by info hashes whose storage opened:
    /// libtorrent does so once their metadata arrived, whether or not its
    /// alert was kept. By disk, not key, so that a signal still waiting
    /// when its torrent is removed never names a later add of that hash.
    fetched: Mutex<Vec<Fetched>>,
}

impl HostState {
    pub fn new(runtime: Handle, wake: Arc<Notify>) -> Arc<Self> {
        Arc::new(Self {
            runtime,
            wake,
            core: Mutex::new(None),
            expected: Mutex::new(HashMap::new()),
            attached: Mutex::new(HashMap::new()),
            fetched: Mutex::new(Vec::new()),
        })
    }

    /// The storage libtorrent will open as `key` is `disk`.
    /// `false`, and nothing changes, when `key` is expected already: one
    /// torrent is added once.
    pub fn expect(&self, key: StorageKey, disk: Arc<TorrentDisk>) -> bool {
        let mut expected = lock(&self.expected);
        if expected.contains_key(&key) {
            return false;
        }
        expected.insert(key, disk);
        true
    }

    /// Forgets `key`, if it is still `disk`'s.
    pub fn forget(&self, key: &StorageKey, disk: &Arc<TorrentDisk>) {
        let mut expected = lock(&self.expected);
        if expected.get(key).is_some_and(|known| Arc::ptr_eq(known, disk)) {
            expected.remove(key);
        }
    }

    /// The torrents whose metadata arrived since the last call.
    pub fn take_fetched(&self) -> Vec<Fetched> {
        std::mem::take(&mut *lock(&self.fetched))
    }

    /// Whether `fetched`'s disk is still the one expected for its key: its
    /// add has not returned yet, or it is added.
    pub fn is_expected(&self, fetched: &Fetched) -> bool {
        let expected = lock(&self.expected);
        let known = expected.get(&fetched.key);
        known.is_some_and(|known| Arc::ptr_eq(known, &fetched.disk))
    }

    /// Keeps `fetched` for the next [`HostState::take_fetched`].
    pub fn keep_fetched(&self, fetched: Fetched) {
        lock(&self.fetched).push(fetched);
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
        if disk.layout.is_none() {
            let disk = Arc::clone(&disk);
            self.0.keep_fetched(Fetched { key, disk });
            self.0.wake.notify_one();
        }
        if let (Some(layout), Some(core)) = (disk.layout.clone(), core) {
            let completions = Arc::new(Forward {
                core,
                disk: Arc::downgrade(&disk),
            });
            let storage = Arc::clone(&disk.storage);
            let (queue, worker) = worker(layout, storage, completions.clone());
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
