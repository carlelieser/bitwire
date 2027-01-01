use std::sync::Arc;

use bw_core::checksum::with_pieces;
use bw_core::ports::JobRecord;

use super::{Attempt, Prepared};
use crate::actor::Halt;
use crate::segmented::RangeChecks;

impl Attempt<'_> {
    pub(super) async fn range_checks(&self, prepared: &Prepared) -> Result<Arc<RangeChecks>, Halt> {
        let job = self.shared.jobs.get(self.id).await.map_err(|_| Halt::Gone)?;
        Ok(Arc::new(RangeChecks::new(&job, prepared.resource.size)))
    }

    pub(super) async fn keep_learned(&self, range_checks: &RangeChecks) -> Result<(), Halt> {
        let jobs = &self.shared.jobs;
        let job = jobs.get(self.id).await.map_err(|_| Halt::Gone)?;
        let Some(learned) = range_checks.learned(&job) else {
            return Ok(());
        };
        let keep = |job: &mut JobRecord| {
            job.content.ignores_content_digest = learned.is_ignored;
            job.content.has_seen_content_digest = learned.has_seen_digests;
            job.content.checksums = with_pieces(&job.content.checksums, learned.pieces);
        };
        jobs.update(self.id, keep, Vec::new())
            .await
            .map(drop)
            .map_err(crate::halt::gone)
    }
}
