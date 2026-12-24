//! A removal call as the model follows it, and which of its batches
//! holds each job.

use bw_app::{Data, Group};
use bw_core::ids::{JobId, RemovalId};

use super::det::HashSet;
use super::oracle::Open;

/// A removal call as the model follows it.
#[derive(Clone, Debug)]
pub struct Removing {
    /// Its ids, each once, in order: the engine batches these.
    pub ids: Vec<JobId>,
    pub data: Data,
    pub expect: Option<Group>,
    pub into: Option<RemovalId>,
    pub into_open: Open,
    /// Its jobs seen off the list while it ran.
    pub absent: HashSet<JobId>,
    /// Its jobs seen on the list outside the group it confirmed.
    pub unfit: HashSet<JobId>,
    /// Its jobs another removal named while it ran.
    pub contested: HashSet<JobId>,
    /// The first of its batches the store refused.
    pub refused: Option<usize>,
    /// Its client went away; the batch it was in runs on.
    pub is_dropped: bool,
}

impl Removing {
    /// The batch `id` is in.
    pub fn batch_of(&self, id: JobId) -> Option<usize> {
        let index = self.ids.iter().position(|one| *one == id)?;
        Some(index / super::world::BATCH)
    }

    /// Whether one batch holds every job of `ids`.
    pub fn batches_together(&self, ids: &[JobId]) -> bool {
        let batches: HashSet<Option<usize>> = ids.iter().map(|id| self.batch_of(*id)).collect();
        batches.len() == 1 && !batches.contains(&None)
    }
}
