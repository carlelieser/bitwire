//! The checkpointer (ARCHITECTURE §7.1): once per interval it syncs every
//! running job's part, then stores all their segment maps and byte counts in
//! one transaction.

use std::sync::{Arc, Weak};
use std::time::Duration;

use bw_core::ids::JobId;
use bw_core::ports::{DomainEvent, StateWrite, StorageError, StorageErrorKind};

use crate::AppError;
use crate::engine::{Core, Shared};
use crate::halt::STORE_FULL;
use crate::jobs::Jobs;
use crate::progress::{Coverage, Progress, Snapshot};

/// Stores the progress of the jobs [`Jobs`] tracks.
#[derive(Debug, Default)]
pub(crate) struct Checkpointer {
    /// One checkpoint at a time, so an older snapshot never lands after a newer one.
    running: tokio::sync::Mutex<()>,
}

/// One job's synced snapshot, ready to store.
struct Synced {
    progress: Arc<Progress>,
    snapshot: Snapshot,
}

impl Checkpointer {
    /// Stops tracking `job`, once any checkpoint underway has finished
    /// with its part.
    pub async fn untrack(&self, jobs: &Jobs, job: JobId) {
        jobs.untrack(job);
        drop(self.running.lock().await);
    }

    /// Stores every job that wrote since the last checkpoint.
    pub async fn checkpoint_all(&self, shared: &Shared) {
        let _running = self.running.lock().await;
        checkpoint(shared, shared.jobs.tracked(), false).await;
    }

    /// Stores one job now, changed or not, as it stops or completes.
    pub async fn checkpoint_one(
        &self,
        shared: &Shared,
        progress: &Arc<Progress>,
    ) -> Result<(), StorageError> {
        let _running = self.running.lock().await;
        checkpoint(shared, vec![Arc::clone(progress)], true).await;
        progress.failure().map_or(Ok(()), Err)
    }
}

async fn checkpoint(shared: &Shared, tracked: Vec<Arc<Progress>>, is_forced: bool) {
    let now = shared.jobs.clock.now();
    let mut synced = Vec::new();
    for progress in tracked {
        let Some(snapshot) = progress.take_snapshot(now, is_forced) else {
            continue;
        };
        match shared.storage.flush(&progress.part).await {
            Ok(()) => synced.push(Synced { progress, snapshot }),
            Err(error) => progress.fail(error),
        }
    }
    if synced.is_empty() {
        return;
    }
    if let Err(error) = store(shared, &synced).await {
        for entry in synced {
            entry.progress.fail(error.clone());
        }
        return;
    }
    publish(shared, &synced);
}

/// One transaction for every job; jobs removed meanwhile are skipped.
async fn store(shared: &Shared, synced: &[Synced]) -> Result<(), StorageError> {
    let entries = synced.iter().map(|entry| {
        let completed = entry.snapshot.coverage.completed_bytes();
        let map = match &entry.snapshot.coverage {
            Coverage::Blocks(map) => Some(StateWrite::PutSegmentMap {
                resource: entry.progress.resource,
                map: map.encode(),
            }),
            Coverage::Prefix(_) => None,
        };
        (Arc::clone(&entry.progress), completed, map.into_iter().collect())
    });
    shared.jobs.checkpoint(entries.collect()).await.map_err(stored_error)
}

fn stored_error(error: AppError) -> StorageError {
    let (kind, operation) = match error {
        AppError::DataFolderFull { .. } => (StorageErrorKind::NoSpace, STORE_FULL),
        _ => (StorageErrorKind::Other, "checkpoint"),
    };
    StorageError {
        kind,
        operation,
        path: None,
        message: error.to_string(),
    }
}

fn publish(shared: &Shared, synced: &[Synced]) {
    for entry in synced {
        shared.jobs.events.publish(DomainEvent::JobProgress {
            job: entry.progress.job,
            completed_bytes: entry.snapshot.coverage.completed_bytes(),
            total_bytes: match &entry.snapshot.coverage {
                Coverage::Blocks(map) => Some(map.size()),
                Coverage::Prefix(_) => None,
            },
            bytes_per_second: entry.snapshot.bytes_per_second,
            connections: entry.snapshot.connections,
            verified_bytes: None,
        });
    }
}

/// Checkpoints every `interval` while a job is tracked, until the engine
/// is gone; with none, it waits for one and never wakes on the clock.
pub(crate) async fn run(core: Weak<Core>, interval: Duration) {
    let Some((clock, mut tracking)) = core.upgrade().map(|core| {
        let jobs = &core.shared.jobs;
        (Arc::clone(&jobs.clock), jobs.tracking())
    }) else {
        return;
    };
    loop {
        if tracking.wait_for(|count| *count > 0).await.is_err() {
            return;
        }
        clock.sleep(interval.max(Duration::from_millis(1))).await;
        let Some(core) = core.upgrade() else {
            return;
        };
        core.shared.checkpointer.checkpoint_all(&core.shared).await;
    }
}
