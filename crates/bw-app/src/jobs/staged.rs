//! A change of state staged under the jobs lock, then stored with others
//! in one batch.

use bw_core::api::job::JobErrorView;
use bw_core::checksum::Checksum;
use bw_core::ids::JobId;
use bw_core::job::State;
use bw_core::ports::{DomainEvent, JobRecord, StateWrite};
use bw_core::trusted_time::Reading;

use super::removing;
use super::running::Waiting;
use super::{Change, Jobs, allowed, edited, forget_the_last_state, stamp, stored};
use crate::{AppError, log};

/// A job as its change leaves it, and the writes that store it.
pub(super) struct Staged {
    job: JobRecord,
    previous: State,
    /// The job's checksums before the change, so only a change stores them.
    before: Vec<Checksum>,
    /// Stored ahead of the job: the change's own extra writes.
    extra: Vec<StateWrite>,
    /// Stored after the job: its waiting log entries and its notes.
    after: Vec<StateWrite>,
    waiting: Waiting,
}

impl Staged {
    /// Gives back the log entries the change took, as it is not stored.
    pub fn give_back(self) {
        self.waiting.restore();
    }

    pub fn into_parts(self) -> (JobRecord, State, Vec<StateWrite>, Waiting) {
        let mut writes = self.extra;
        writes.extend(stored(&self.job, &self.before));
        writes.extend(self.after);
        (self.job, self.previous, writes, self.waiting)
    }

    fn is_newly_complete(&self) -> bool {
        self.previous != State::Complete && self.job.state == State::Complete
    }

    /// A private download that has just completed, whose row its batch
    /// deletes (FEATURES F-7.3).
    fn is_private_end(&self) -> bool {
        self.is_newly_complete() && self.job.is_private_download
    }
}

impl Jobs {
    /// `change` applied to `job` at `now`, with the writes that store it,
    /// not stored yet; the caller holds the lock.
    pub(super) fn staged(
        &self,
        mut job: JobRecord,
        change: Change<impl FnOnce(&mut JobRecord)>,
        now: Reading,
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
            forget_the_last_state(&mut job, current);
        }
        let before = edited(&mut job, change.edit);
        job.state = current;
        stamp(&mut job, previous, now.wall);
        let logged = log::transition(change.event, previous, &job);
        let waiting = Waiting::take(self.progress(id));
        let mut after: Vec<StateWrite> = waiting.writes(id).collect();
        let notes = change.notes.into_iter().chain(logged);
        after.extend(notes.map(|event| log::note(id, now.wall, event)));
        Ok(Staged {
            job,
            previous,
            before,
            extra: change.extra,
            after,
            waiting,
        })
    }

    /// Stores the staged changes in one batch, with the completion order's
    /// places for the jobs that have just completed and the deletion of the
    /// private ones, and publishes each change of state, then each private
    /// job's removal; stores none when the batch fails.
    pub(super) async fn store(
        &self,
        mut staged: Vec<Staged>,
        now: Reading,
    ) -> Result<Vec<JobRecord>, AppError> {
        let placed = match self.place_newly_complete(&mut staged, now).await {
            Ok(placed) => placed,
            Err(error) => {
                staged.into_iter().for_each(Staged::give_back);
                return Err(error);
            }
        };
        let mut writes = Vec::new();
        let mut waiting = Vec::with_capacity(staged.len());
        let mut changed = Vec::with_capacity(staged.len());
        let ended: Vec<JobId> = staged
            .iter()
            .filter(|one| one.is_private_end())
            .map(|one| one.job.id)
            .collect();
        for one in staged {
            writes.extend(one.extra);
            writes.extend(stored(&one.job, &one.before));
            writes.extend(one.after);
            waiting.push(one.waiting);
            changed.push((one.job, one.previous));
        }
        writes.extend(placed);
        writes.extend(ended.iter().copied().map(StateWrite::DeleteJob));
        if let Err(error) = self.write(writes).await {
            waiting.into_iter().for_each(Waiting::restore);
            return Err(error);
        }
        let jobs = self.publish_changes(changed, now);
        for job in ended {
            self.events.publish(DomainEvent::JobRemoved { job });
        }
        Ok(jobs)
    }

    /// Gives the staged jobs that have just completed, in order, their
    /// places, and returns the writes that store the order's new end.
    async fn place_newly_complete(
        &self,
        staged: &mut [Staged],
        now: Reading,
    ) -> Result<Vec<StateWrite>, AppError> {
        let mut completed: Vec<JobRecord> = staged
            .iter()
            .filter(|one| one.is_newly_complete() && !one.job.is_private_download)
            .map(|one| one.job.clone())
            .collect();
        let placed = self.place_completed_at(&mut completed, now).await?;
        for job in completed {
            if let Some(one) = staged.iter_mut().find(|one| one.job.id == job.id) {
                one.job = job;
            }
        }
        Ok(placed)
    }

    pub(super) fn publish_changes(&self, changed: Vec<(JobRecord, State)>, now: Reading) -> Vec<JobRecord> {
        let mut jobs = Vec::with_capacity(changed.len());
        for (job, previous) in changed {
            self.bandwidth.follow(&job);
            if previous != job.state {
                let state = DomainEvent::JobState {
                    job: job.id,
                    name: job.name.clone(),
                    previous,
                    current: job.state,
                    error: JobErrorView::of(&job),
                    last_error: JobErrorView::retried(&job).map(Box::new),
                    at: now.wall,
                };
                self.events.publish(state);
            }
            jobs.push(job);
        }
        jobs
    }
}
