//! Moving jobs in the list and between queues, numbering every job's
//! position afresh.

use std::collections::{HashMap, HashSet};

use bw_core::ids::{JobId, QueueId};
use bw_core::ports::{JobRecord, StateWrite};

use super::{Jobs, stored};
use crate::AppError;

/// A change to one job's record, stored with `extra` writes in one
/// batch; with `queue`, the job also moves to the bottom of that queue.
pub(crate) struct Edit<F> {
    pub edit: F,
    pub extra: Vec<StateWrite>,
    pub queue: Option<QueueId>,
}

/// A job whose record changed, and whether it is now in another queue or
/// category than it was.
pub struct Changed {
    pub job: JobRecord,
    pub has_moved: bool,
}

/// Where [`Jobs::arrange`] puts jobs: first or last of all, or just
/// before another job.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placement {
    Top,
    Bottom,
    Before(JobId),
}

impl Jobs {
    /// Moves `ids`, keeping their order, to `placement`, and into `queue`
    /// when given; numbers every job's position afresh. Returns the jobs
    /// whose record changed, and the ids of no job, which stay out.
    pub async fn arrange(
        &self,
        ids: &[JobId],
        placement: Placement,
        queue: Option<QueueId>,
    ) -> Result<(Vec<Changed>, Vec<JobId>), AppError> {
        let _guard = self.lock.lock().await;
        let (changed, missing) = self.arranged(ids, placement, queue).await?;
        let puts = changed
            .iter()
            .map(|changed| StateWrite::put_job(changed.job.clone()));
        self.state.commit(puts.collect()).await?;
        changed
            .iter()
            .for_each(|changed| self.bandwidth.follow(&changed.job));
        Ok((changed, missing))
    }

    /// Applies `change` to job `id` in one batch. Returns every job whose
    /// record changed; changes none when the job or the batch fails.
    pub async fn edit(
        &self,
        id: JobId,
        change: Edit<impl FnOnce(&mut JobRecord)>,
    ) -> Result<Vec<Changed>, AppError> {
        let _guard = self.lock.lock().await;
        let mut changed = match change.queue {
            Some(queue) => self.arranged(&[id], Placement::Bottom, Some(queue)).await?.0,
            None => vec![Changed {
                job: self.get(id).await?,
                has_moved: false,
            }],
        };
        let edited = changed.iter_mut().find(|changed| changed.job.id == id);
        let edited = edited.ok_or(AppError::UnknownJob(id))?;
        let (before, category) = (edited.job.checksums.clone(), edited.job.category.clone());
        (change.edit)(&mut edited.job);
        edited.has_moved |= edited.job.category != category;
        let mut writes = change.extra;
        writes.extend(stored(&edited.job, &before));
        let others = changed.iter().filter(|other| other.job.id != id);
        writes.extend(others.map(|other| StateWrite::put_job(other.job.clone())));
        self.state.commit(writes).await?;
        changed
            .iter()
            .for_each(|changed| self.bandwidth.follow(&changed.job));
        Ok(changed)
    }

    /// The jobs whose record [`Jobs::arrange`] changes, as it changes
    /// them, not stored yet, and the ids of no job; the caller holds the lock.
    async fn arranged(
        &self,
        ids: &[JobId],
        placement: Placement,
        queue: Option<QueueId>,
    ) -> Result<(Vec<Changed>, Vec<JobId>), AppError> {
        let chosen: HashSet<JobId> = ids.iter().copied().collect();
        let (mut moved, mut rest): (Vec<JobRecord>, Vec<JobRecord>) = self
            .state
            .jobs(None)
            .await?
            .into_iter()
            .partition(|job| chosen.contains(&job.id));
        let found: HashSet<JobId> = moved.iter().map(|job| job.id).collect();
        let missing = ids.iter().filter(|id| !found.contains(id)).copied().collect();
        let at = slot(&rest, placement, &chosen)?;
        let was_in: HashMap<JobId, QueueId> = moved.iter().map(|job| (job.id, job.queue)).collect();
        for job in &mut moved {
            job.queue = queue.unwrap_or(job.queue);
        }
        rest.splice(at..at, moved);
        let has_moved = |job: &JobRecord| was_in.get(&job.id).is_some_and(|was| *was != job.queue);
        let changed = renumber(rest, &chosen);
        let changed = changed.into_iter().map(|job| Changed {
            has_moved: has_moved(&job),
            job,
        });
        Ok((changed.collect(), missing))
    }
}

/// The index in `rest` that `placement` names.
fn slot(rest: &[JobRecord], placement: Placement, chosen: &HashSet<JobId>) -> Result<usize, AppError> {
    match placement {
        Placement::Top => Ok(0),
        Placement::Bottom => Ok(rest.len()),
        Placement::Before(target) if chosen.contains(&target) => Err(AppError::InvalidInput(
            "a job cannot move before itself".to_owned(),
        )),
        Placement::Before(target) => rest
            .iter()
            .position(|job| job.id == target)
            .ok_or(AppError::UnknownJob(target)),
    }
}

/// Gives each job its index as position; returns the moved jobs and those
/// whose position changed.
fn renumber(jobs: Vec<JobRecord>, chosen: &HashSet<JobId>) -> Vec<JobRecord> {
    let mut changed = Vec::new();
    for (index, mut job) in jobs.into_iter().enumerate() {
        let position = i64::try_from(index).unwrap_or(i64::MAX);
        if job.position != position || chosen.contains(&job.id) {
            job.position = position;
            changed.push(job);
        }
    }
    changed
}
