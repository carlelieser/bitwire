//! What `job.add` does with an input whose chosen name a file has.

use bw_core::path::ConflictPolicy;
use bw_core::ports::JobRecord;

use super::Extras;
use crate::engine::Shared;
use crate::{AppError, Engine};

impl Shared {
    /// Whether an add leaves `record` out: its chosen name is a file's and
    /// its policy is `Skip`, as its folder's volume compares names.
    pub(crate) async fn is_left_out(&self, record: &JobRecord, is_chosen: bool) -> Result<bool, AppError> {
        if !is_chosen || record.conflict.policy != ConflictPolicy::Skip {
            return Ok(false);
        }
        let target = self.target(record, &record.name)?;
        self.storage.exists(&target).await.map_err(AppError::Storage)
    }
}

impl Engine {
    /// Leaves out each job under `ConflictPolicy::Skip` whose chosen name a
    /// file has, as the folder's volume compares names; returns their
    /// positions in the adds, in order.
    pub(super) async fn leave_out_existing(
        &self,
        records: &mut Vec<JobRecord>,
        extras: &mut Extras,
    ) -> Result<Vec<usize>, AppError> {
        let shared = &self.core.shared;
        let mut kept = Vec::with_capacity(records.len());
        let mut positions = Vec::new();
        for record in records.drain(..) {
            let is_chosen = extras.named.contains(&record.id);
            if shared.is_left_out(&record, is_chosen).await? {
                positions.extend(extras.positions.get(&record.id));
                extras.left_out.insert(record.id);
            } else {
                kept.push(record);
            }
        }
        *records = kept;
        positions.sort_unstable();
        Ok(positions)
    }
}
