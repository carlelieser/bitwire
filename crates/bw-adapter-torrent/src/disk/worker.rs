//! One torrent's disk jobs, done in the order they came, through the
//! core's storage. In order, so a read or hash sees every write before
//! it and a fence means what it says, with no cache of its own.

use std::future::Future;
use std::ops::Range;
use std::pin::Pin;
use std::sync::Arc;

use bw_core::ports::{StorageError, StorageErrorKind, StoragePort};
use bytes::{Bytes, BytesMut};
use tokio::sync::mpsc;

use super::hash::{self, BLOCK};
use super::{Completions, DiskDone, DiskJob, Layout, PieceHashes, Target};

/// Hands jobs to a torrent's worker. `submit` never blocks, so it may be
/// called from libtorrent's network thread.
#[derive(Clone, Debug)]
pub struct DiskQueue {
    jobs: mpsc::UnboundedSender<DiskJob>,
}

impl DiskQueue {
    /// Queues `job`; `false` once the worker has stopped.
    pub fn submit(&self, job: DiskJob) -> bool {
        self.jobs.send(job).is_ok()
    }
}

struct Worker {
    layout: Layout,
    storage: Arc<dyn StoragePort>,
}

/// A torrent's worker, for its owner to run or spawn. It holds the
/// torrent's storage until it ends or is dropped.
pub type DiskWorker = Pin<Box<dyn Future<Output = ()> + Send>>;

/// The worker of one torrent and the queue that feeds it. The worker ends
/// once every queue is dropped and the jobs before are done.
pub fn worker(
    layout: Layout,
    storage: Arc<dyn StoragePort>,
    completions: Arc<dyn Completions>,
) -> (DiskQueue, DiskWorker) {
    let (jobs, queued) = mpsc::unbounded_channel();
    let worker = Worker { layout, storage };
    let mut pending = Pending {
        queued,
        running: None,
        completions,
    };
    let run = async move {
        while let Some(job) = pending.queued.recv().await {
            pending.running = Some(job.clone());
            let done = worker.run(job).await;
            pending.running = None;
            pending.completions.complete(done);
        }
    };
    (DiskQueue { jobs }, Box::pin(run))
}

/// The jobs not done when the worker stops or is dropped, the one it was
/// in the middle of included: each completes as a failure, since
/// libtorrent waits for every job it handed over before its session can
/// end.
struct Pending {
    queued: mpsc::UnboundedReceiver<DiskJob>,
    running: Option<DiskJob>,
    completions: Arc<dyn Completions>,
}

impl Drop for Pending {
    fn drop(&mut self) {
        if let Some(job) = self.running.take() {
            self.completions.complete(stopped(job));
        }
        self.queued.close();
        while let Ok(job) = self.queued.try_recv() {
            self.completions.complete(stopped(job));
        }
    }
}

/// The operation of the failure a job that was never run completes with.
const STOPPED: &str = "stop";

/// Whether `error` is that of a job never run because its worker stopped:
/// no fault of the storage.
pub fn is_stopped(error: &StorageError) -> bool {
    error.operation == STOPPED
}

/// What a job that was never run completes with.
pub fn stopped(job: DiskJob) -> DiskDone {
    let error = || {
        let message = "the torrent's disk worker stopped".to_owned();
        failure(StorageErrorKind::Other, STOPPED, message)
    };
    match job {
        DiskJob::Read { id, .. } => DiskDone::Read {
            id,
            result: Err(error()),
        },
        DiskJob::Write { id, .. } => DiskDone::Write {
            id,
            result: Err(error()),
        },
        DiskJob::Hash { id, .. } => DiskDone::Hash {
            id,
            result: Err(error()),
        },
        DiskJob::BlockHash { id, .. } => DiskDone::BlockHash {
            id,
            result: Err(error()),
        },
        DiskJob::Fence { id, .. } => DiskDone::Fence {
            id,
            result: Err(error()),
        },
    }
}

impl Worker {
    async fn run(&self, job: DiskJob) -> DiskDone {
        match job {
            DiskJob::Read {
                id,
                piece,
                offset,
                len,
            } => DiskDone::Read {
                id,
                result: self.read_piece(piece, offset, u64::from(len)).await,
            },
            DiskJob::Write {
                id,
                piece,
                offset,
                data,
            } => DiskDone::Write {
                id,
                result: self.write(piece, offset, data).await,
            },
            DiskJob::Hash {
                id,
                piece,
                is_v1,
                v2_blocks,
            } => DiskDone::Hash {
                id,
                result: self.hash(piece, is_v1, v2_blocks).await,
            },
            DiskJob::BlockHash { id, piece, offset } => DiskDone::BlockHash {
                id,
                result: self.block_hash(piece, offset).await,
            },
            DiskJob::Fence { id, is_flushing } => self.fence(id, is_flushing).await,
        }
    }

    async fn fence(&self, id: u64, is_flushing: bool) -> DiskDone {
        let result = match is_flushing {
            true => self.flush().await,
            false => Ok(()),
        };
        DiskDone::Fence { id, result }
    }

    async fn read_piece(&self, piece: u32, offset: u32, len: u64) -> Result<Bytes, StorageError> {
        let range = self
            .layout
            .span(piece, offset, len)
            .ok_or_else(|| outside("read_at"))?;
        self.read(range).await
    }

    async fn read(&self, range: Range<u64>) -> Result<Bytes, StorageError> {
        let mut bytes = BytesMut::with_capacity(usize::try_from(range.end - range.start).unwrap_or(0));
        for (target, span) in self.layout.slices(range) {
            let len = span.end - span.start;
            match target {
                Target::Part { part, offset } => {
                    let read = self.storage.read_at(&part, offset..offset + len).await?;
                    if read.len() as u64 != len {
                        return Err(short_read(len, read.len()));
                    }
                    bytes.extend_from_slice(&read);
                }
                Target::Zeros => bytes.resize(bytes.len() + len as usize, 0),
                Target::Absent => return Err(absent("read_at")),
            }
        }
        Ok(bytes.freeze())
    }

    async fn write(&self, piece: u32, offset: u32, data: Bytes) -> Result<(), StorageError> {
        let range = self
            .layout
            .span(piece, offset, data.len() as u64)
            .ok_or_else(|| outside("write_at"))?;
        for (target, span) in self.layout.slices(range.clone()) {
            let within = (span.start - range.start) as usize..(span.end - range.start) as usize;
            match target {
                Target::Part { part, offset } => {
                    self.storage.write_at(&part, offset, data.slice(within)).await?
                }
                Target::Zeros => {}
                Target::Absent => return Err(absent("write_at")),
            }
        }
        Ok(())
    }

    async fn hash(&self, piece: u32, is_v1: bool, v2_blocks: u32) -> Result<PieceHashes, StorageError> {
        let whole = self.layout.piece(piece).ok_or_else(|| outside("read_at"))?;
        let data_len = self
            .layout
            .piece_data(piece)
            .map_or(0, |data| data.end - data.start);
        let bytes = self.read(whole).await?;
        let asked = hash::Asked { is_v1, v2_blocks };
        let hashing = move || hash::piece_hashes(&bytes, data_len as usize, asked);
        tokio::task::spawn_blocking(hashing)
            .await
            .map_err(|error| hashing_failed(&error))
    }

    async fn block_hash(&self, piece: u32, offset: u32) -> Result<[u8; 32], StorageError> {
        let data = self.layout.piece_data(piece).ok_or_else(|| outside("read_at"))?;
        let start = data.start + u64::from(offset);
        if start >= data.end {
            return Err(outside("read_at"));
        }
        let block = self.read(start..data.end.min(start + BLOCK as u64)).await?;
        let hashing = move || hash::block_hash(&block);
        tokio::task::spawn_blocking(hashing)
            .await
            .map_err(|error| hashing_failed(&error))
    }

    /// Flushes every part, the rest still after one fails; the first
    /// failure is the outcome.
    async fn flush(&self) -> Result<(), StorageError> {
        let mut outcome = Ok(());
        for part in self.layout.parts() {
            let flushed = self.storage.flush(&part).await;
            if outcome.is_ok() {
                outcome = flushed;
            }
        }
        outcome
    }
}

fn failure(kind: StorageErrorKind, operation: &'static str, message: String) -> StorageError {
    StorageError {
        kind,
        operation,
        path: None,
        message,
    }
}

fn outside(operation: &'static str) -> StorageError {
    let message = "the bytes asked for are outside their piece or the torrent".to_owned();
    failure(StorageErrorKind::Other, operation, message)
}

fn absent(operation: &'static str) -> StorageError {
    let message = "the bytes belong to a file the job has no part for".to_owned();
    failure(StorageErrorKind::UnknownPart, operation, message)
}

fn short_read(wanted: u64, got: usize) -> StorageError {
    let message = format!("read {got} of {wanted} bytes");
    failure(StorageErrorKind::Other, "read_at", message)
}

fn hashing_failed(error: &tokio::task::JoinError) -> StorageError {
    failure(
        StorageErrorKind::Other,
        "hash",
        format!("hashing stopped: {error}"),
    )
}
