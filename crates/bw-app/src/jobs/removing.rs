//! Jobs a removal is taking off the list. From the mark until the removal
//! stores its batch or gives the jobs back, none of them starts, resumes,
//! waits out a retry, or queues again: the scheduler, the retry and host
//! timers, and the commands all change a job through `Jobs::staged`, which
//! refuses such a change, and an attempt checks before it starts.

use std::collections::HashSet;
use std::sync::Mutex;

use bw_core::ids::JobId;
use bw_core::job::Event;

use super::Jobs;

#[derive(Debug, Default)]
pub(super) struct Removing(Mutex<HashSet<JobId>>);

impl Removing {
    fn lock(&self) -> std::sync::MutexGuard<'_, HashSet<JobId>> {
        self.0.lock().expect("removing lock")
    }
}

/// Whether `event` would start the job, or queue it to start.
pub(super) fn starts(event: Event) -> bool {
    matches!(
        event,
        Event::SlotGranted | Event::WaitEnded | Event::Resume(_) | Event::Retry | Event::RefreshSource
    )
}

impl Jobs {
    /// Marks the jobs of `ids` no other batch has marked as being removed,
    /// under the jobs lock, so a change that would start one lands before
    /// the mark or is refused; those are the batch's to unmark.
    pub async fn mark_removing(&self, ids: &[JobId]) -> Vec<JobId> {
        let _guard = self.lock.lock().await;
        let mut removing = self.removing.lock();
        ids.iter().copied().filter(|id| removing.insert(*id)).collect()
    }

    /// Lets the jobs of `ids`, which the caller marked, start again.
    pub fn unmark_removing(&self, ids: &[JobId]) {
        let mut removing = self.removing.lock();
        for id in ids {
            removing.remove(id);
        }
    }

    pub fn is_being_removed(&self, id: JobId) -> bool {
        self.removing.lock().contains(&id)
    }
}
