//! One engine's disk: the shared memory storage behind the engine's fence,
//! with gates before a Trash move, a restore from the Trash, a part's
//! deletion, a read of a part, as a verify hashes it, and a finalize. What the storage did is copied into the ledger
//! as it happens, from the storage's own record.

use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use bw_core::path::{ConflictPolicy, FinalPath, NameFolding, PartHandle, TargetPath};
use bw_core::ports::{Beneath, FinishedFile, FreeSpace, Preallocate, StorageError, StoragePort, Trashed};
use bw_testkit::fakes::MemoryStorage;
use bytes::Bytes;

use super::fence::{Fence, Gate, Gates};
use super::ledger::{Entry, Ledger};

#[derive(Clone)]
pub struct SharedDisk {
    pub inner: Arc<MemoryStorage>,
    pub ledger: Arc<Ledger>,
    pub gates: Arc<Gates>,
    /// How many of the storage's operations the ledger has.
    noted: Arc<Mutex<usize>>,
}

impl SharedDisk {
    pub fn new(inner: Arc<MemoryStorage>, ledger: Arc<Ledger>, gates: Arc<Gates>) -> Self {
        Self {
            inner,
            ledger,
            gates,
            noted: Arc::default(),
        }
    }

    pub fn disk(&self, fence: &Arc<Fence>) -> Arc<dyn StoragePort> {
        Arc::new(ModelDisk {
            shared: self.clone(),
            fence: Arc::clone(fence),
        })
    }

    /// Copies what the storage did since the last copy into the ledger.
    pub fn note_ops(&self) {
        let mut noted = self.noted.lock().expect("noted");
        let ops = self.inner.ops();
        for op in &ops[*noted..] {
            self.ledger.note(Entry::Op(op.clone()));
        }
        *noted = ops.len();
    }
}

/// A gate before a call, and what the ledger says of a call it holds.
struct Held {
    gate: Gate,
    name: &'static str,
    file: Option<PathBuf>,
}

struct ModelDisk {
    shared: SharedDisk,
    fence: Arc<Fence>,
}

impl ModelDisk {
    async fn plain<T>(&self, call: impl Future<Output = T>) -> T {
        self.fence.still().await;
        let outcome = call.await;
        self.shared.note_ops();
        outcome
    }

    /// Runs `call` past its gate on a task of its own, as the real disk
    /// runs it on a thread: a caller that stops waiting leaves it running.
    async fn detached<T, F>(&self, held: Held, call: impl FnOnce(Arc<MemoryStorage>) -> F) -> T
    where
        T: Send + 'static,
        F: Future<Output = T> + Send + 'static,
    {
        let (shared, fence) = (self.shared.clone(), Arc::clone(&self.fence));
        let call = call(Arc::clone(&shared.inner));
        let task = tokio::spawn(async move {
            let Held { gate, name, file } = held;
            fence.alive(name).await;
            let ledger = &shared.ledger;
            shared
                .gates
                .pass(gate, || ledger.note(Entry::Held(name, file)))
                .await;
            fence.still().await;
            let outcome = call.await;
            shared.note_ops();
            outcome
        });
        task.await.expect("a storage call never panics")
    }
}

#[async_trait]
impl StoragePort for ModelDisk {
    async fn prepare(
        &self,
        target: &TargetPath,
        size: Option<u64>,
        preallocate: Preallocate,
    ) -> Result<PartHandle, StorageError> {
        self.plain(self.shared.inner.prepare(target, size, preallocate))
            .await
    }

    async fn prepare_beneath(
        &self,
        file: &Beneath,
        size: Option<u64>,
        preallocate: Preallocate,
    ) -> Result<PartHandle, StorageError> {
        self.plain(self.shared.inner.prepare_beneath(file, size, preallocate))
            .await
    }

    async fn create_part(&self, file: &Beneath, head: Bytes) -> Result<PartHandle, StorageError> {
        self.plain(self.shared.inner.create_part(file, head)).await
    }

    async fn write_at(&self, part: &PartHandle, offset: u64, data: Bytes) -> Result<(), StorageError> {
        self.plain(self.shared.inner.write_at(part, offset, data)).await
    }

    async fn read_at(&self, part: &PartHandle, range: Range<u64>) -> Result<Bytes, StorageError> {
        let held = Held {
            gate: Gate::Hash,
            name: "read_at",
            file: self.shared.inner.target_of(*part),
        };
        let part = *part;
        let call = |inner: Arc<MemoryStorage>| async move { inner.read_at(&part, range).await };
        self.detached(held, call).await
    }

    async fn flush(&self, part: &PartHandle) -> Result<(), StorageError> {
        self.plain(self.shared.inner.flush(part)).await
    }

    async fn size(&self, part: &PartHandle) -> Result<u64, StorageError> {
        self.plain(self.shared.inner.size(part)).await
    }

    async fn close(&self, part: PartHandle) -> Result<(), StorageError> {
        self.plain(self.shared.inner.close(part)).await
    }

    async fn finalize(&self, part: PartHandle, policy: ConflictPolicy) -> Result<FinalPath, StorageError> {
        let held = Held {
            gate: Gate::Finalize,
            name: "finalize",
            file: self.shared.inner.target_of(part),
        };
        let call = |inner: Arc<MemoryStorage>| async move { inner.finalize(part, policy).await };
        self.detached(held, call).await
    }

    async fn discard(&self, part: PartHandle) -> Result<(), StorageError> {
        let held = Held {
            gate: Gate::Discard,
            name: "discard",
            file: self.shared.inner.target_of(part),
        };
        let call = |inner: Arc<MemoryStorage>| async move { inner.discard(part).await };
        self.detached(held, call).await
    }

    async fn relocate(&self, from: &TargetPath, to: &TargetPath) -> Result<(), StorageError> {
        self.plain(self.shared.inner.relocate(from, to)).await
    }

    async fn trash(&self, file: &TargetPath) -> Result<Trashed, StorageError> {
        let held = Held {
            gate: Gate::Trash,
            name: "trash",
            file: Some(file.as_path().to_owned()),
        };
        let file = file.clone();
        let call = |inner: Arc<MemoryStorage>| async move { inner.trash(&file).await };
        self.detached(held, call).await
    }

    async fn restore(&self, trashed: &str, file: &TargetPath) -> Result<(), StorageError> {
        let held = Held {
            gate: Gate::Untrash,
            name: "restore",
            file: Some(file.as_path().to_owned()),
        };
        let (trashed, file) = (trashed.to_owned(), file.clone());
        let call = |inner: Arc<MemoryStorage>| async move { inner.restore(&trashed, &file).await };
        self.detached(held, call).await
    }

    async fn open_finished(&self, folder: &Path, placed: &str) -> Result<FinishedFile, StorageError> {
        self.plain(self.shared.inner.open_finished(folder, placed)).await
    }

    async fn remove_dir_if_empty(&self, folder: &Path) -> Result<(), StorageError> {
        self.plain(self.shared.inner.remove_dir_if_empty(folder)).await
    }

    async fn exists(&self, file: &TargetPath) -> Result<bool, StorageError> {
        self.plain(self.shared.inner.exists(file)).await
    }

    async fn part_size(&self, target: &TargetPath) -> Result<Option<u64>, StorageError> {
        self.plain(self.shared.inner.part_size(target)).await
    }

    async fn is_folder(&self, file: &TargetPath) -> Result<bool, StorageError> {
        self.plain(self.shared.inner.is_folder(file)).await
    }

    async fn name_folding(&self, folder: &Path) -> Result<NameFolding, StorageError> {
        self.plain(self.shared.inner.name_folding(folder)).await
    }

    async fn check_folder(&self, folder: &Path) -> Result<(), StorageError> {
        self.plain(self.shared.inner.check_folder(folder)).await
    }

    async fn free_space(&self, folder: &Path) -> Result<FreeSpace, StorageError> {
        self.plain(self.shared.inner.free_space(folder)).await
    }
}
