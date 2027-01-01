//! A change to a job first takes the log entries its connections noted, so
//! they are stored ahead of the entries the change logs.

use std::collections::BTreeMap;
use std::sync::{Arc, MutexGuard};

use bw_core::ids::JobId;
use bw_core::log::LogEntry;
use bw_core::ports::StateWrite;
use tokio::sync::watch;

use super::Jobs;
use crate::progress::Progress;
use crate::{AppError, log};

/// The checkpointer waits on the count, so an idle engine never wakes for it.
pub(super) struct Running {
    jobs: std::sync::Mutex<BTreeMap<JobId, Arc<Progress>>>,
    count: watch::Sender<usize>,
}

impl Default for Running {
    fn default() -> Self {
        Self {
            jobs: std::sync::Mutex::default(),
            count: watch::Sender::new(0),
        }
    }
}

impl Jobs {
    pub async fn checkpoint(
        &self,
        entries: Vec<(Arc<Progress>, u64, Vec<StateWrite>)>,
    ) -> Result<(), AppError> {
        let _guard = self.lock.lock().await;
        let mut writes = Vec::new();
        let mut taken = Vec::new();
        for (progress, completed_bytes, extra) in entries {
            let mut job = match self.get(progress.job).await {
                Ok(job) => job,
                Err(AppError::UnknownJob(_)) => continue,
                Err(error) => {
                    taken.into_iter().for_each(Waiting::restore);
                    return Err(error);
                }
            };
            job.content.completed_bytes = completed_bytes;
            writes.push(StateWrite::put_job(job));
            writes.extend(extra);
            let waiting = Waiting::take(Some(Arc::clone(&progress)));
            writes.extend(waiting.writes(progress.job));
            taken.push(waiting);
        }
        let stored = self.write(writes).await;
        if stored.is_err() {
            taken.into_iter().for_each(Waiting::restore);
        }
        stored.map(|_| ())
    }

    pub fn track(&self, progress: Arc<Progress>) {
        let mut running = self.running();
        running.insert(progress.job, progress);
        self.running.count.send_replace(running.len());
    }

    pub fn untrack(&self, job: JobId) {
        let mut running = self.running();
        running.remove(&job);
        self.running.count.send_replace(running.len());
    }

    pub fn tracking(&self) -> watch::Receiver<usize> {
        self.running.count.subscribe()
    }

    pub fn progress(&self, job: JobId) -> Option<Arc<Progress>> {
        self.running().get(&job).cloned()
    }

    pub fn tracked(&self) -> Vec<Arc<Progress>> {
        self.running().values().cloned().collect()
    }

    fn running(&self) -> MutexGuard<'_, BTreeMap<JobId, Arc<Progress>>> {
        self.running.jobs.lock().expect("running jobs lock")
    }
}

pub(super) struct Waiting {
    progress: Option<Arc<Progress>>,
    entries: Vec<LogEntry>,
}

impl Waiting {
    pub fn take(progress: Option<Arc<Progress>>) -> Self {
        let entries = progress
            .as_ref()
            .map(|progress| progress.take_notes())
            .unwrap_or_default();
        Self { progress, entries }
    }

    pub fn writes(&self, job: JobId) -> impl Iterator<Item = StateWrite> {
        let entries = self.entries.clone().into_iter();
        entries.map(move |entry| log::note(job, entry.at, entry.event))
    }

    pub fn restore(self) {
        if let Some(progress) = self.progress {
            progress.restore_notes(self.entries);
        }
    }
}
