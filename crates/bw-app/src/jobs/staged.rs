//! A change of state staged under the jobs lock, then stored with others
//! in one batch.

use bw_core::job::State;
use bw_core::ports::{DomainEvent, JobRecord, StateWrite};
use bw_core::time::Timestamp;

use super::removing;
use super::running::Waiting;
use super::{Change, Jobs, allowed, forget_the_last_state, stamp, stored};
use crate::{AppError, log};

/// A job as its change leaves it, and the writes that store it.
pub(super) struct Staged {
    job: JobRecord,
    previous: State,
    at: Timestamp,
    writes: Vec<StateWrite>,
    waiting: Waiting,
}

impl Staged {
    /// Gives back the log entries the change took, as it is not stored.
    pub fn give_back(self) {
        self.waiting.restore();
    }
}

impl Jobs {
    /// `change` applied to `job`, with the writes that store it, not
    /// stored yet; the caller holds the lock.
    pub(super) fn staged(
        &self,
        mut job: JobRecord,
        change: Change<impl FnOnce(&mut JobRecord)>,
        at: Timestamp,
    ) -> Result<Staged, AppError> {
        let (id, previous) = (job.id, job.state);
        if removing::is_refused(change.event, change.command) && self.is_marked_for(id, change.event) {
            return Err(AppError::NotAllowed {
                job: id,
                state: previous,
                command: change.command,
            });
        }
        let current = allowed(&job, change.event, change.command)?;
        if previous != current {
            forget_the_last_state(&mut job);
        }
        let before = job.checksums.clone();
        (change.edit)(&mut job);
        job.state = current;
        stamp(&mut job, previous, at);
        let logged = log::transition(change.event, previous, &job);
        let waiting = Waiting::take(self.progress(id));
        let mut writes = change.extra;
        writes.extend(stored(&job, &before));
        writes.extend(waiting.writes(id));
        let notes = change.notes.into_iter().chain(logged);
        writes.extend(notes.map(|event| log::note(id, at, event)));
        Ok(Staged {
            job,
            previous,
            at,
            writes,
            waiting,
        })
    }

    /// Stores the staged changes in one batch and publishes each change of
    /// state; stores none when the batch fails.
    pub(super) async fn store(&self, staged: Vec<Staged>) -> Result<Vec<JobRecord>, AppError> {
        let mut writes = Vec::new();
        let mut waiting = Vec::with_capacity(staged.len());
        let mut changed = Vec::with_capacity(staged.len());
        for one in staged {
            writes.extend(one.writes);
            waiting.push(one.waiting);
            changed.push((one.job, one.previous, one.at));
        }
        if let Err(error) = self.state.commit(writes).await {
            waiting.into_iter().for_each(Waiting::restore);
            return Err(error.into());
        }
        let mut jobs = Vec::with_capacity(changed.len());
        for (job, previous, at) in changed {
            self.bandwidth.follow(&job);
            if previous != job.state {
                let (current, job) = (job.state, job.id);
                let state = DomainEvent::JobState {
                    job,
                    previous,
                    current,
                    at,
                };
                self.events.publish(state);
            }
            jobs.push(job);
        }
        Ok(jobs)
    }
}
