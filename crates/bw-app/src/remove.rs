//! `job.remove`: taking a job off the list, and what happens to its data.

use bw_core::ids::{JobId, RemovalId};
use bw_core::job::State;
use bw_core::ports::JobRecord;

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
        let batch = self
            .whole(move |engine| async move { engine.remove_batch(vec![id], removing).await })
            .await?;
        match batch.jobs.skipped.first().map(|skip| skip.reason) {
            Some(Skip::Gone) => return Err(AppError::UnknownJob(id)),
            // Another call is removing it.
            Some(Skip::StateChanged) => {
                let state = self.core.shared.jobs.get(id).await?.state;
                let command = "job.remove";
                return Err(AppError::NotAllowed { job: id, state, command });
            }
            _ => {}
        }
        Ok(undo.finish())
    }
}
