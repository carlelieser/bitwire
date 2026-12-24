//! Jobs whose verified part is being moved into place. A job begins
//! placing only while no removal has it marked, checked under the jobs
//! lock, and a removal waits for a job of its batch that began first: so a
//! removal judges a job either before its file exists or once it is
//! complete, never between (ARCHITECTURE §9.2).

use std::collections::HashSet;
use std::sync::Mutex;

use bw_core::ids::JobId;
use tokio::sync::Notify;

use super::Jobs;

#[derive(Debug, Default)]
pub(super) struct Placing {
    jobs: Mutex<HashSet<JobId>>,
    /// Told whenever a job ends placing.
    placed: Notify,
}

impl Placing {
    fn jobs(&self) -> std::sync::MutexGuard<'_, HashSet<JobId>> {
        self.jobs.lock().expect("placing lock")
    }
}

/// A job placing its file, until dropped.
pub(crate) struct Placed<'a> {
    jobs: &'a Jobs,
    id: JobId,
}

impl Drop for Placed<'_> {
    fn drop(&mut self) {
        self.jobs.placing.jobs().remove(&self.id);
        self.jobs.placing.placed.notify_waiters();
    }
}

impl Jobs {
    /// Job `id` placing its file, unless a removal has it marked.
    pub async fn begin_placing(&self, id: JobId) -> Option<Placed<'_>> {
        let _guard = self.lock.lock().await;
        if self.is_being_removed(id) {
            return None;
        }
        self.placing.jobs().insert(id);
        Some(Placed { jobs: self, id })
    }

    /// The jobs of `ids` placing their file now.
    pub fn placing_of(&self, ids: &[JobId]) -> Vec<JobId> {
        let placing = self.placing.jobs();
        ids.iter().copied().filter(|id| placing.contains(id)).collect()
    }

    /// Returns once none of `ids` is placing its file.
    pub async fn until_placed(&self, ids: &[JobId]) {
        loop {
            let placed = self.placing.placed.notified();
            let mut placed = std::pin::pin!(placed);
            placed.as_mut().enable();
            let is_placing = {
                let placing = self.placing.jobs();
                ids.iter().any(|id| placing.contains(id))
            };
            if !is_placing {
                return;
            }
            placed.await;
        }
    }
}
