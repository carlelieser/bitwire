//! The disk writer pool (ARCHITECTURE §7.1, §7.5): dedicated threads write
//! queued bytes at their offsets, off the async runtime. Each part's queue
//! holds at most [`QUEUE_BYTES`], so a slow disk slows the network reads
//! that feed it instead of growing memory.

use std::collections::VecDeque;
use std::fs::File;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard};

use bw_core::ports::StorageError;
use bytes::Bytes;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

use crate::io;

/// The most bytes one part may have waiting for the disk.
pub(crate) const QUEUE_BYTES: u32 = 16 * 1024 * 1024;

/// Contiguous queued writes merge into one write of at most this many bytes.
pub(crate) const MERGE_BYTES: usize = 1024 * 1024;

/// A part file and the writes waiting for it.
#[derive(Debug)]
pub(crate) struct Queue {
    pub path: PathBuf,
    pub file: File,
    budget: Arc<Semaphore>,
    state: Mutex<QueueState>,
}

#[derive(Debug, Default)]
struct QueueState {
    pending: VecDeque<Pending>,
    /// A writer thread has this queue; it clears the flag when it runs dry.
    is_scheduled: bool,
    /// The first write that failed; later writes are dropped unwritten.
    failure: Option<StorageError>,
}

#[derive(Debug)]
struct Pending {
    offset: u64,
    data: Bytes,
    /// Returns its bytes to the queue's budget once written.
    _permit: OwnedSemaphorePermit,
}

impl Queue {
    pub fn new(path: PathBuf, file: File) -> Self {
        Self {
            path,
            file,
            budget: Arc::new(Semaphore::new(QUEUE_BYTES as usize)),
            state: Mutex::default(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, QueueState> {
        self.state.lock().expect("write queue lock")
    }

    fn failure(&self) -> Result<(), StorageError> {
        self.lock().failure.clone().map_or(Ok(()), Err)
    }

    /// Waits until every write queued so far reached the file, then reports
    /// the first one that failed.
    pub async fn drain(&self) -> Result<(), StorageError> {
        let all = self
            .budget
            .acquire_many(QUEUE_BYTES)
            .await
            .expect("write budget never closes");
        drop(all);
        self.failure()
    }

    /// Drops writes not yet started; a discarded part needs none of them.
    pub fn forget(&self) {
        self.lock().pending.clear();
    }

    /// The next write: the oldest queued one, merged with the writes that
    /// continue it, up to [`MERGE_BYTES`]. `None` unschedules the queue.
    fn next_batch(&self) -> Option<(u64, Vec<Pending>)> {
        let mut state = self.lock();
        let Some(first) = state.pending.pop_front() else {
            state.is_scheduled = false;
            return None;
        };
        let offset = first.offset;
        let mut end = offset + first.data.len() as u64;
        let mut merged = first.data.len();
        let mut batch = vec![first];
        while let Some(next) = state.pending.front() {
            if next.offset != end || merged + next.data.len() > MERGE_BYTES {
                break;
            }
            end += next.data.len() as u64;
            merged += next.data.len();
            batch.extend(state.pending.pop_front());
        }
        Some((offset, batch))
    }

    fn fail(&self, error: StorageError) {
        let mut state = self.lock();
        state.failure.get_or_insert(error);
        state.pending.clear();
    }
}

/// Threads that write queued bytes; they exit when the pool is dropped.
#[derive(Debug)]
pub(crate) struct Pool {
    ready: Mutex<Sender<Arc<Queue>>>,
}

impl Pool {
    pub fn new(threads: usize) -> Self {
        let (ready, queues) = channel::<Arc<Queue>>();
        Self::spawn(threads, queues);
        Self {
            ready: Mutex::new(ready),
        }
    }

    fn spawn(threads: usize, queues: Receiver<Arc<Queue>>) {
        let queues = Arc::new(Mutex::new(queues));
        for number in 0..threads.max(1) {
            let queues = Arc::clone(&queues);
            std::thread::Builder::new()
                .name(format!("bw-disk-writer-{number}"))
                .spawn(move || work(&queues))
                .expect("start a disk writer thread");
        }
    }

    /// Queues `data` for `offset`, first waiting while the part's queue is full.
    pub async fn write(&self, queue: &Arc<Queue>, offset: u64, data: Bytes) -> Result<(), StorageError> {
        queue.failure()?;
        let wanted = u32::try_from(data.len()).unwrap_or(u32::MAX).min(QUEUE_BYTES);
        let permit = Arc::clone(&queue.budget)
            .acquire_many_owned(wanted)
            .await
            .expect("write budget never closes");
        let needs_thread = {
            let mut state = queue.lock();
            state.pending.push_back(Pending {
                offset,
                data,
                _permit: permit,
            });
            !std::mem::replace(&mut state.is_scheduled, true)
        };
        if needs_thread {
            let ready = self.ready.lock().expect("writer pool lock");
            ready
                .send(Arc::clone(queue))
                .expect("disk writer threads outlive the pool");
        }
        Ok(())
    }
}

fn work(queues: &Mutex<Receiver<Arc<Queue>>>) {
    loop {
        let next = queues.lock().expect("writer pool lock").recv();
        let Ok(queue) = next else {
            return;
        };
        write_all(&queue);
    }
}

/// Writes batches until the queue runs dry.
fn write_all(queue: &Queue) {
    while let Some((offset, batch)) = queue.next_batch() {
        if let Err(error) = write_batch(queue, offset, &batch) {
            queue.fail(error);
        }
    }
}

fn write_batch(queue: &Queue, offset: u64, batch: &[Pending]) -> Result<(), StorageError> {
    let written = match batch {
        [only] => io::write_at(&queue.file, offset, &only.data),
        _ => {
            let mut merged = Vec::with_capacity(MERGE_BYTES);
            for pending in batch {
                merged.extend_from_slice(&pending.data);
            }
            io::write_at(&queue.file, offset, &merged)
        }
    };
    written.map_err(|error| io::storage_error("write_at", &queue.path, &error))
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    /// A pool whose queues only move when the test writes them.
    fn idle_pool() -> (Pool, Receiver<Arc<Queue>>) {
        let (ready, queues) = channel();
        (
            Pool {
                ready: Mutex::new(ready),
            },
            queues,
        )
    }

    fn queue() -> (tempfile::TempDir, Arc<Queue>) {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("part.bwpart");
        let file = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&path)
            .expect("open");
        (dir, Arc::new(Queue::new(path, file)))
    }

    fn bytes(len: usize, fill: u8) -> Bytes {
        Bytes::from(vec![fill; len])
    }

    #[tokio::test]
    async fn a_full_queue_holds_the_next_write_until_the_disk_catches_up() {
        let (pool, _queues) = idle_pool();
        let (_dir, queue) = queue();
        let mib = 1024 * 1024;
        for block in 0..16 {
            pool.write(&queue, block * mib as u64, bytes(mib, 1))
                .await
                .expect("fits the budget");
        }

        let over = tokio::time::timeout(
            Duration::from_millis(50),
            pool.write(&queue, 16 * mib as u64, bytes(mib, 2)),
        );
        assert!(
            over.await.is_err(),
            "a 17th MiB must wait while 16 MiB are queued"
        );

        write_all(&queue);
        pool.write(&queue, 16 * mib as u64, bytes(mib, 2))
            .await
            .expect("room after writing");
    }

    #[test]
    fn contiguous_writes_merge_up_to_the_limit() {
        let (_dir, queue) = queue();
        let (pool, _queues) = idle_pool();
        let half = MERGE_BYTES / 2;
        tokio::runtime::Builder::new_current_thread()
            .build()
            .expect("runtime")
            .block_on(async {
                for (offset, len) in [(0, half), (half, half), (2 * half, half), (10 * half, 1)] {
                    pool.write(&queue, offset as u64, bytes(len, 7))
                        .await
                        .expect("queued");
                }
            });

        let sizes = |batch: Option<(u64, Vec<Pending>)>| batch.map(|(offset, parts)| (offset, parts.len()));
        assert_eq!(
            sizes(queue.next_batch()),
            Some((0, 2)),
            "two halves fill one merged write"
        );
        assert_eq!(sizes(queue.next_batch()), Some((MERGE_BYTES as u64, 1)));
        assert_eq!(
            sizes(queue.next_batch()),
            Some((10 * half as u64, 1)),
            "a gap ends a merge"
        );
        assert!(queue.next_batch().is_none());
    }
}
