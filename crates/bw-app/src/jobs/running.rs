//! The progress of each running job: the checkpointer stores it, and a
//! change to the job first takes the log entries its connections noted,
//! so they are stored ahead of the entries the change logs.

use std::collections::BTreeMap;
use std::sync::{Arc, MutexGuard};

use bw_core::ids::JobId;
use bw_core::log::LogEntry;
use bw_core::ports::StateWrite;

use super::Jobs;
use crate::log;
use crate::progress::Progress;

pub(super) type Running = std::sync::Mutex<BTreeMap<JobId, Arc<Progress>>>;

impl Jobs {
    pub fn track(&self, progress: Arc<Progress>) {
        self.running().insert(progress.job, progress);
    }

    pub fn untrack(&self, job: JobId) {
        self.running().remove(&job);
    }

    /// The progress of `job` while it runs.
    pub fn progress(&self, job: JobId) -> Option<Arc<Progress>> {
        self.running().get(&job).cloned()
    }

    pub fn tracked(&self) -> Vec<Arc<Progress>> {
        self.running().values().cloned().collect()
    }

    fn running(&self) -> MutexGuard<'_, BTreeMap<JobId, Arc<Progress>>> {
        self.running.lock().expect("running jobs lock")
    }
}

/// The entries a job's connections noted, taken for one batch, and given
/// back when the batch fails.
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
