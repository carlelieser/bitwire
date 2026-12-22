//! The checkpointer (ARCHITECTURE §7.1): once per interval it syncs every
//! running job's part, then stores all their segment maps and byte counts in
//! one transaction.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use bw_core::ids::JobId;
use bw_core::ports::{DomainEvent, StateWrite, StorageError, StorageErrorKind};

use crate::engine::{Core, Shared};
use crate::progress::{Coverage, Progress, Snapshot};

/// Running jobs whose progress the checkpointer stores.
#[derive(Debug, Default)]
pub(crate) struct Checkpointer {
    tracked: Mutex<HashMap<JobId, Arc<Progress>>>,
    /// One checkpoint at a time, so an older snapshot never lands after a newer one.
    running: tokio::sync::Mutex<()>,
}

/// One job's synced snapshot, ready to store.
struct Synced {
    progress: Arc<Progress>,
    snapshot: Snapshot,
}

impl Checkpointer {
    pub fn track(&self, progress: Arc<Progress>) {
        self.lock().insert(progress.job, progress);
    }

    /// Stops tracking `job`, once any checkpoint underway has finished
    /// with its part.
    pub async fn untrack(&self, job: JobId) {
        self.lock().remove(&job);
        drop(self.running.lock().await);
    }

    /// The progress of `job` while it runs.
    pub fn progress(&self, job: JobId) -> Option<Arc<Progress>> {
        self.lock().get(&job).cloned()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<JobId, Arc<Progress>>> {
        self.tracked.lock().expect("checkpointer lock")
    }

    /// Stores every job that wrote since the last checkpoint.
    pub async fn checkpoint_all(&self, shared: &Shared) {
        let _running = self.running.lock().await;
        let tracked: Vec<Arc<Progress>> = self.lock().values().cloned().collect();
        checkpoint(shared, tracked, false).await;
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
            Err(error) => progress.fail(error, snapshot.notes),
        }
    }
    if synced.is_empty() {
        return;
    }
    if let Err(error) = store(shared, &synced).await {
        for entry in synced {
            entry.progress.fail(error.clone(), entry.snapshot.notes);
        }
        return;
    }
    publish(shared, &synced);
}

/// One transaction for every job; jobs removed meanwhile are skipped.
async fn store(shared: &Shared, synced: &[Synced]) -> Result<(), StorageError> {
    let entries = synced.iter().map(|entry| {
        let completed = entry.snapshot.coverage.completed_bytes();
        let job = entry.progress.job;
        let map = match &entry.snapshot.coverage {
            Coverage::Blocks(map) => Some(StateWrite::PutSegmentMap {
                resource: entry.progress.resource,
                map: map.encode(),
            }),
            Coverage::Prefix(_) => None,
        };
        let notes = entry.snapshot.notes.iter().cloned();
        let logged = notes.map(|entry| StateWrite::AppendLog { job, entry });
        (job, completed, map.into_iter().chain(logged).collect())
    });
    shared
        .jobs
        .checkpoint(entries.collect())
        .await
        .map_err(|error| StorageError {
            kind: StorageErrorKind::Other,
            operation: "checkpoint",
            path: None,
            message: error.to_string(),
        })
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

/// Checkpoints every `interval` until the engine is gone.
pub(crate) async fn run(core: Weak<Core>, interval: Duration) {
    let Some(clock) = core.upgrade().map(|core| Arc::clone(&core.shared.jobs.clock)) else {
        return;
    };
    loop {
        clock.sleep(interval.max(Duration::from_millis(1))).await;
        let Some(core) = core.upgrade() else {
            return;
        };
        core.shared.checkpointer.checkpoint_all(&core.shared).await;
    }
}
