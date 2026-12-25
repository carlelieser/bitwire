use bw_app::{Data, Group};
use bw_core::ids::{JobId, RemovalId};

use super::det::HashSet;
use super::oracle::Open;

#[derive(Clone, Debug)]
pub struct Removing {
    /// Its ids, each once, in order: the engine batches these.
    pub ids: Vec<JobId>,
    pub data: Data,
    pub expect: Option<Group>,
    pub into: Option<RemovalId>,
    pub into_open: Open,
    pub absent: HashSet<JobId>,
    pub unfit: HashSet<JobId>,
    pub contested: HashSet<JobId>,
    pub refused: Option<usize>,
    pub is_dropped: bool,
}

impl Removing {
    pub fn batch_of(&self, id: JobId) -> Option<usize> {
        let index = self.ids.iter().position(|one| *one == id)?;
        Some(index / super::world::BATCH)
    }

    pub fn batches_together(&self, ids: &[JobId]) -> bool {
        let batches: HashSet<Option<usize>> = ids.iter().map(|id| self.batch_of(*id)).collect();
        batches.len() == 1 && !batches.contains(&None)
    }
}
