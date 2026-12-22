//! Moving jobs in the list and between queues, numbering every job's
//! position afresh.

use std::collections::HashSet;

use bw_core::ids::{JobId, QueueId};
use bw_core::ports::{JobRecord, StateWrite};

use super::Jobs;
use crate::AppError;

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
    /// whose record changed; changes none when an id is unknown.
    pub async fn arrange(
        &self,
        ids: &[JobId],
        placement: Placement,
        queue: Option<QueueId>,
    ) -> Result<Vec<JobRecord>, AppError> {
        let _guard = self.lock.lock().await;
        let changed = self.arranged(ids, placement, queue).await?;
        self.state
            .commit(changed.iter().cloned().map(StateWrite::put_job).collect())
            .await?;
        changed.iter().for_each(|job| self.bandwidth.follow(job));
        Ok(changed)
    }

    /// The jobs whose record [`Jobs::arrange`] changes, as it changes
    /// them, not stored yet; the caller holds the lock.
    async fn arranged(
        &self,
        ids: &[JobId],
        placement: Placement,
        queue: Option<QueueId>,
    ) -> Result<Vec<JobRecord>, AppError> {
        let chosen: HashSet<JobId> = ids.iter().copied().collect();
        let (mut moved, mut rest): (Vec<JobRecord>, Vec<JobRecord>) = self
            .state
            .jobs(None)
            .await?
            .into_iter()
            .partition(|job| chosen.contains(&job.id));
        if let Some(missing) = ids.iter().find(|id| !moved.iter().any(|job| job.id == **id)) {
            return Err(AppError::UnknownJob(*missing));
        }
        let at = slot(&rest, placement, &chosen)?;
        for job in &mut moved {
            job.queue = queue.unwrap_or(job.queue);
        }
        rest.splice(at..at, moved);
        Ok(renumber(rest, &chosen))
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
