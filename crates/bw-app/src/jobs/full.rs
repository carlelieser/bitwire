//! Job states a full store refused, held until it has room (ARCHITECTURE §8.1).

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use bw_core::bounded::Label;
use bw_core::ids::JobId;
use bw_core::ports::{JobRecord, StateError, StateErrorKind, StateWrite, StoragePort};

use super::{Change, Jobs};
use crate::AppError;

struct PendingState {
    job: JobRecord,
    writes: Vec<StateWrite>,
}

pub(super) struct Taken(Vec<PendingState>);

impl Taken {
    pub fn writes(&self) -> impl Iterator<Item = StateWrite> + '_ {
        self.0.iter().flat_map(|state| state.writes.iter().cloned())
    }
}

#[derive(Default)]
pub(super) struct StoreFull {
    /// `None` for a store kept in memory.
    data_folder: Option<(Arc<dyn StoragePort>, PathBuf)>,
    pending: Mutex<Vec<PendingState>>,
}

impl StoreFull {
    pub fn take(&self) -> Taken {
        Taken(std::mem::take(&mut *self.pending()))
    }

    /// Older states go first, so the store sees them in the order they were
    /// made; a job's older state is dropped where a newer one is held.
    pub fn restore(&self, taken: Taken) {
        let mut pending = self.pending();
        let newer = std::mem::take(&mut *pending);
        let is_older = |state: &PendingState| newer.iter().any(|held| held.job.id == state.job.id);
        pending.extend(taken.0.into_iter().filter(|state| !is_older(state)));
        pending.extend(newer);
    }

    fn hold(&self, job: JobRecord, writes: Vec<StateWrite>) {
        let mut pending = self.pending();
        pending.retain(|state| state.job.id != job.id);
        pending.push(PendingState { job, writes });
    }

    fn job(&self, id: JobId) -> Option<JobRecord> {
        let pending = self.pending();
        let held = pending.iter().find(|state| state.job.id == id);
        held.map(|state| state.job.clone())
    }

    fn pending(&self) -> std::sync::MutexGuard<'_, Vec<PendingState>> {
        self.pending.lock().expect("pending states")
    }
}

impl Jobs {
    pub fn with_data_folder(mut self, storage: Arc<dyn StoragePort>) -> Self {
        let data_folder = self.state.folder().map(|folder| (storage, folder));
        self.full = StoreFull {
            data_folder,
            ..StoreFull::default()
        };
        self
    }

    pub async fn data_volume(&self) -> Option<Label> {
        let (storage, folder) = self.full.data_folder.as_ref()?;
        let space = storage.free_space(folder).await.ok()?;
        Some(Label::cut(space.volume))
    }

    pub(super) async fn refusal(&self, error: StateError) -> AppError {
        if error.kind != StateErrorKind::NoSpace {
            return AppError::State(error);
        }
        AppError::DataFolderFull {
            volume: self.data_volume().await,
        }
    }

    pub(super) fn held_state(&self, id: JobId) -> Option<JobRecord> {
        self.full.job(id)
    }

    pub fn overlaid(&self, mut jobs: Vec<JobRecord>) -> Vec<JobRecord> {
        for job in &mut jobs {
            if let Some(held) = self.full.job(job.id) {
                *job = held;
            }
        }
        jobs
    }

    /// Like [`Jobs::apply_change`], but a change the store has no room for
    /// is still published, so a job never stays Running.
    pub async fn apply_or_hold(
        &self,
        id: JobId,
        change: Change<impl FnOnce(&mut JobRecord)>,
    ) -> Result<JobRecord, AppError> {
        let _guard = self.lock.lock().await;
        let job = self.get(id).await?;
        let now = self.reading();
        let staged = self.staged(job, change, now)?;
        let (job, previous, writes, waiting) = staged.into_parts();
        match self.write(writes.clone()).await {
            Ok(()) => {}
            Err(AppError::DataFolderFull { .. }) => self.full.hold(job.clone(), writes),
            Err(error) => {
                waiting.restore();
                return Err(error);
            }
        }
        let mut published = self.publish_changes(vec![(job, previous)], now);
        Ok(published.remove(0))
    }

    pub async fn flush_held(&self) {
        let count = self.full.pending().len();
        if count == 0 || self.write(Vec::new()).await.is_ok() {
            return;
        }
        let line = format!(
            "store_pending_lost {{ count: {count} }}: the disk under Bitwire's data was full as it \
             stopped, so the latest state of {count} job(s) was not stored; the next start goes on \
             from each one's last stored state"
        );
        drop(self.warnings.send(line));
    }
}
