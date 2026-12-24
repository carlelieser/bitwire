//! `job.remove`: taking a job off the list, and what happens to its data.

use bw_core::ids::{JobId, RemovalId};
use bw_core::job::State;
use bw_core::ports::{DomainEvent, HistoryEntry, JobRecord, StateWrite};

use crate::bulk::Skip;
use crate::remove_batch::Removing;
use crate::{AppError, Engine};

/// What removing a job does with what it downloaded.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Data {
    /// Deletes an unfinished part, which nothing else can open, and leaves a
    /// finished file.
    #[default]
    KeepFinished,
    /// Leaves an unfinished part too.
    Keep,
    /// Deletes an unfinished part and moves a finished file to the Trash.
    Delete,
}

/// The state group a client confirmed a job in (`job.remove`'s `expect`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    /// Complete.
    Finished,
    /// In any other state.
    Unfinished,
}

impl Group {
    pub fn of(state: State) -> Self {
        if state == State::Complete {
            Self::Finished
        } else {
            Self::Unfinished
        }
    }
}

/// How to remove jobs: what happens to their data, and the group the
/// client confirmed each was in, when it says.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Removal {
    pub data: Data,
    pub expect: Option<Group>,
}

impl Removal {
    /// Whether `job` is still in the group the client confirmed.
    pub(crate) fn is_expected(&self, job: &JobRecord) -> bool {
        self.expect.is_none_or(|group| group == Group::of(job.state))
    }
}

impl Engine {
    /// Removes the job as [`Engine::remove_jobs`] removes one, and returns
    /// the removal Undo can bring it back by, unless that removal is final.
    pub async fn remove(&self, id: JobId, data: Data) -> Result<Option<RemovalId>, AppError> {
        self.remove_one(id, data, false).await
    }

    /// Removes the job with no Undo, as forgetting it or an add that
    /// replaces it does.
    pub(crate) async fn remove_for_good(&self, id: JobId) -> Result<(), AppError> {
        self.remove_one(id, Data::KeepFinished, true).await.map(drop)
    }

    async fn remove_one(&self, id: JobId, data: Data, is_final: bool) -> Result<Option<RemovalId>, AppError> {
        let undo = self.open_undo(is_final);
        let removing = Removing {
            removal: Removal { data, expect: None },
            undo: undo.id,
        };
        let batch = self.remove_whole(&[id], removing).await?;
        match batch.jobs.skipped.first().map(|skip| skip.reason) {
            Some(Skip::Gone) => return Err(AppError::UnknownJob(id)),
            // Another call is removing it.
            Some(Skip::StateChanged) => {
                let state = self.core.shared.jobs.get(id).await?.state;
                let command = "job.remove";
                return Err(AppError::NotAllowed {
                    job: id,
                    state,
                    command,
                });
            }
            _ => {}
        }
        Ok(undo.finish())
    }

    /// Removes a job the retention pass listed, as a person's removal from
    /// the history does, but keeps nothing for undo: only while it is still
    /// the completion the pass listed and no removal has it marked, checked
    /// under the jobs lock through the delete. A job that is gone, has
    /// started again, came back by Undo, which gives it a new place in the
    /// order, or is being removed stays as it is.
    pub(crate) async fn expire(&self, listed: HistoryEntry) -> Result<(), AppError> {
        let jobs = &self.core.shared.jobs;
        let held = jobs.hold().await;
        let stored = jobs.state.job(listed.job).await?;
        let is_listed_completion = stored.is_some_and(|job| {
            let is_complete = job.state == State::Complete;
            let is_same = (job.completion, job.ages_from) == (Some(listed.completion), listed.ages_from);
            is_complete && is_same
        });
        if !is_listed_completion || jobs.is_being_removed(listed.job) {
            return Ok(());
        }
        held.commit(vec![StateWrite::DeleteJob(listed.job)]).await?;
        drop(held);
        jobs.events.publish(DomainEvent::JobRemoved { job: listed.job });
        self.core.kick();
        Ok(())
    }
}
