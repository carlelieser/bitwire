//! One torrent's disk as the session sees it: its worker's queue, the
//! reads held while uploading is off, and the first storage failure.

use std::sync::{Arc, Mutex};

use bw_core::ports::{StorageError, StoragePort};
use tokio::sync::Notify;
use tokio::task::JoinHandle;

use super::forward::Forward;
use super::lock;
use crate::disk::{Completions as _, DiskDone, DiskJob, DiskQueue, Layout};

/// One torrent's disk, from before libtorrent opens its storage until the
/// session leaves.
pub struct TorrentDisk {
    /// `None` while only the metadata is fetched: every job then fails.
    pub(super) layout: Option<Layout>,
    pub(super) storage: Arc<dyn StoragePort>,
    failure: Mutex<Option<StorageError>>,
    pub(super) io: Mutex<Io>,
    wake: Arc<Notify>,
    max_held_reads: usize,
}

#[derive(Default)]
pub(super) struct Io {
    pub(super) queue: Option<DiskQueue>,
    pub(super) worker: Option<JoinHandle<()>>,
    pub(super) completions: Option<Arc<Forward>>,
    /// Reads wait here while uploading is off: no byte is sent for them.
    held: Option<Vec<DiskJob>>,
}

impl Io {
    /// Lets the worker go; reads still held complete as failures, as
    /// libtorrent waits for every job before its session can end.
    pub(super) fn stop(&mut self) {
        self.queue = None;
        let held = self.held.take().unwrap_or_default();
        if let Some(completions) = &self.completions {
            for job in held {
                completions.complete(DiskDone::Stopped(job));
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
            max_held_reads: usize::MAX,
        }
    }

    /// Holds at most `max` reads while uploading is off.
    pub fn with_held_reads(self, max: usize) -> Self {
        Self {
            max_held_reads: max,
            ..self
        }
    }

    pub fn held_reads(&self) -> usize {
        lock(&self.io).held.as_ref().map_or(0, Vec::len)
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

    /// Lets the worker go, and waits until every job it was given is done:
    /// from then on no job of this torrent reaches its storage, as any
    /// later one is refused.
    pub async fn drain(&self) {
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

    /// Drains the worker, then flushes every part, the rest still after
    /// one fails; the first failure is the torrent's storage failure, and
    /// the outcome.
    pub async fn close(&self) -> Result<(), StorageError> {
        self.drain().await;
        let parts = self.layout.as_ref().map(Layout::parts).unwrap_or_default();
        let mut outcome = Ok(());
        for part in parts {
            let flushed = self.storage.flush(&part).await;
            if let (Ok(()), Err(error)) = (&outcome, flushed) {
                self.failed(&error);
                outcome = Err(error);
            }
        }
        outcome
    }

    /// Fails every job at once, the one in progress included, without
    /// waiting: the worker is dropped at its next await.
    pub fn abort(&self) {
        let mut io = lock(&self.io);
        io.stop();
        if let Some(worker) = io.worker.take() {
            worker.abort();
        }
    }

    pub(super) fn submit(&self, job: DiskJob) -> bool {
        let mut io = lock(&self.io);
        if !matches!(job, DiskJob::Read { .. }) || io.held.is_none() {
            return io.queue.as_ref().is_some_and(|queue| queue.submit(job));
        }
        let held = io.held.get_or_insert_with(Vec::new);
        held.push(job);
        if held.len() > self.max_held_reads {
            // Refused as a job never run: no storage failure, and libtorrent
            // rejects the request.
            let oldest = held.remove(0);
            if let Some(completions) = &io.completions {
                completions.complete(DiskDone::Stopped(oldest));
            }
        }
        true
    }

    pub(super) fn failed(&self, error: &StorageError) {
        let mut failure = lock(&self.failure);
        if failure.is_none() {
            *failure = Some(error.clone());
        }
        drop(failure);
        self.wake.notify_one();
    }
}
