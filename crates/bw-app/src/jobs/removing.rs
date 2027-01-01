//! From the mark until the removal stores its batch or gives the jobs back,
//! nothing starts or changes them, so a job given back is as it was.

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
    unmarked: Notify,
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

pub(super) fn is_refused(event: Event, command: &str) -> bool {
    starts(event) || command.contains('.')
}

fn starts(event: Event) -> bool {
    matches!(
        event,
        Event::SlotGranted | Event::WaitEnded | Event::Resume(_) | Event::Retry | Event::RefreshSource
    )
}

impl Jobs {
    /// Marks under the jobs lock, so a change that would start a job, or a
    /// placing of its file, lands before the mark or waits.
    pub async fn mark_removing(&self, ids: &[JobId]) -> Vec<JobId> {
        let _guard = self.lock.lock().await;
        let mut marked = self.removing.marked();
        ids.iter().copied().filter(|id| marked.insert(*id)).collect()
    }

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

    pub(super) fn is_marked_for(&self, id: JobId, event: Event) -> bool {
        let marked = self.removing.marked();
        let is_marked = marked.contains(&id);
        if is_marked && event == Event::Pause(PauseReason::All) {
            self.removing.paused_later().insert(id);
        }
        is_marked
    }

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

    pub async fn unless_removing(&self, id: JobId, command: &'static str) -> Result<(), AppError> {
        if !self.is_being_removed(id) {
            return Ok(());
        }
        let state = self.get(id).await?.status.state;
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
