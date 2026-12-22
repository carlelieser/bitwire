//! What `job.add` does with an input whose chosen name a file has.

use bw_core::path::ConflictPolicy;
use bw_core::ports::JobRecord;

use super::Extras;
use crate::{AppError, Engine};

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
            let is_skip = record.conflict.policy == ConflictPolicy::Skip;
            let target = shared.target(&record, &record.name)?;
            if is_chosen && is_skip && shared.storage.exists(&target).await.map_err(AppError::Storage)? {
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
