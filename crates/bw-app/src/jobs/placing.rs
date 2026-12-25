//! A job begins placing only while no removal has it marked, and a removal
//! waits for placing jobs of its batch, so a removal judges a file either
//! before it exists or once it is complete, never between.

use std::collections::HashSet;
use std::sync::Mutex;

use bw_core::ids::JobId;
use tokio::sync::Notify;

use super::Jobs;

#[derive(Debug, Default)]
pub(super) struct Placing {
    jobs: Mutex<HashSet<JobId>>,
    placed: Notify,
}

impl Placing {
    fn jobs(&self) -> std::sync::MutexGuard<'_, HashSet<JobId>> {
        self.jobs.lock().expect("placing lock")
    }
}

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
    pub async fn begin_placing(&self, id: JobId) -> Option<Placed<'_>> {
        let _guard = self.lock.lock().await;
        if self.is_being_removed(id) {
            return None;
        }
        self.placing.jobs().insert(id);
        Some(Placed { jobs: self, id })
    }

    pub fn placing_of(&self, ids: &[JobId]) -> Vec<JobId> {
        let placing = self.placing.jobs();
        ids.iter().copied().filter(|id| placing.contains(id)).collect()
    }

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
