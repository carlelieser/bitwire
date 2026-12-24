//! Jobs a removal is taking off the list. From the mark until the removal
//! stores its batch or gives the jobs back, none of them starts, resumes,
//! waits out a retry, or queues again, and no client command changes one:
//! the scheduler, the retry and host timers, and the commands all change a
//! job through `Jobs::staged`, which refuses such a change, the commands
//! that change more check first, and an attempt checks before it starts.
//! A job's own task that meets a mark waits for the unmark and goes on, so
//! a job the removal gives back is as it was (ARCHITECTURE §9.2).

use std::collections::HashSet;
use std::sync::Mutex;

use bw_core::ids::JobId;
use bw_core::job::{Event, PauseReason};
use tokio::sync::Notify;

use super::Jobs;
use crate::AppError;

#[derive(Debug, Default)]
pub(super) struct Removing {
    marked: Mutex<HashSet<JobId>>,
    /// Told whenever marks are taken away.
    unmarked: Notify,
    /// Marked jobs `engine.pauseAll` passed over, to pause at their unmark.
    paused_later: Mutex<HashSet<JobId>>,
}

impl Removing {
    fn marked(&self) -> std::sync::MutexGuard<'_, HashSet<JobId>> {
        self.marked.lock().expect("removing lock")
    }

    fn paused_later(&self) -> std::sync::MutexGuard<'_, HashSet<JobId>> {
        self.paused_later.lock().expect("paused later lock")
    }
}

/// Whether a marked job refuses `event` from `command`: anything that
/// would start it, and any change a client asks for (commands are named
/// as on the wire, such as `job.pause`).
pub(super) fn is_refused(event: Event, command: &str) -> bool {
    starts(event) || command.contains('.')
}

/// Whether `event` would start the job, or queue it to start.
fn starts(event: Event) -> bool {
    matches!(
        event,
        Event::SlotGranted | Event::WaitEnded | Event::Resume(_) | Event::Retry | Event::RefreshSource
    )
}

impl Jobs {
    /// Marks the jobs of `ids` no other batch has marked as being removed,
    /// under the jobs lock, so a change that would start one, or a placing
    /// of its file, lands before the mark or waits; those are the batch's
    /// to unmark.
    pub async fn mark_removing(&self, ids: &[JobId]) -> Vec<JobId> {
        let _guard = self.lock.lock().await;
        let mut marked = self.removing.marked();
        ids.iter().copied().filter(|id| marked.insert(*id)).collect()
    }

    /// Lets the jobs of `ids`, which the caller marked, start again, and
    /// wakes their tasks that wait for it; returns those `engine.pauseAll`
    /// passed over meanwhile, for the caller to pause.
    pub fn unmark_removing(&self, ids: &[JobId]) -> Vec<JobId> {
        let mut marked = self.removing.marked();
        let mut paused_later = self.removing.paused_later();
        let mut to_pause = Vec::new();
        for id in ids {
            marked.remove(id);
            if paused_later.remove(id) {
                to_pause.push(*id);
            }
        }
        drop((marked, paused_later));
        self.removing.unmarked.notify_waiters();
        to_pause
    }

    /// Whether a removal has job `id` marked, as a change with `event`
    /// finds it; `engine.pauseAll`'s pause of a marked job is remembered,
    /// in the same look, for its unmark.
    pub(super) fn is_marked_for(&self, id: JobId, event: Event) -> bool {
        let marked = self.removing.marked();
        let is_marked = marked.contains(&id);
        if is_marked && event == Event::Pause(PauseReason::All) {
            self.removing.paused_later().insert(id);
        }
        is_marked
    }

    /// Returns once no removal has job `id` marked.
    pub async fn until_unmarked(&self, id: JobId) {
        loop {
            let unmarked = self.removing.unmarked.notified();
            let mut unmarked = std::pin::pin!(unmarked);
            unmarked.as_mut().enable();
            if !self.is_being_removed(id) {
                return;
            }
            unmarked.await;
        }
    }

    /// Refuses `command` on job `id` while a removal has it marked, before
    /// the command changes anything.
    pub async fn unless_removing(&self, id: JobId, command: &'static str) -> Result<(), AppError> {
        if !self.is_being_removed(id) {
            return Ok(());
        }
        let state = self.get(id).await?.state;
        Err(AppError::NotAllowed {
            job: id,
            state,
            command,
        })
    }

    pub fn is_being_removed(&self, id: JobId) -> bool {
        self.removing.marked().contains(&id)
    }
}
