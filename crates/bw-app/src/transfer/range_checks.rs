//! What an attempt's connections learn about the server's `Content-Digest`,
//! kept on the job once they stop (ARCHITECTURE §7.6).

use std::sync::Arc;

use bw_core::checksum::with_pieces;
use bw_core::ports::JobRecord;

use super::{Attempt, Prepared};
use crate::actor::Halt;
use crate::segmented::RangeChecks;

impl Attempt<'_> {
    /// The range checks for the job as it is now.
    pub(super) async fn range_checks(&self, prepared: &Prepared) -> Result<Arc<RangeChecks>, Halt> {
        let job = self.shared.jobs.get(self.id).await.map_err(|_| Halt::Gone)?;
        Ok(Arc::new(RangeChecks::new(&job, prepared.resource.size)))
    }

    /// Stores what the connections learned: that the server sends
    /// `Content-Digest`, that the job ignores it, and the piece checksums
    /// that explain why.
    pub(super) async fn keep_learned(&self, range_checks: &RangeChecks) -> Result<(), Halt> {
        let jobs = &self.shared.jobs;
        let job = jobs.get(self.id).await.map_err(|_| Halt::Gone)?;
        let Some(learned) = range_checks.learned(&job) else {
            return Ok(());
        };
        let keep = |job: &mut JobRecord| {
            job.ignores_content_digest = learned.is_ignored;
            job.has_seen_content_digest = learned.has_seen_digests;
            job.checksums = with_pieces(&job.checksums, learned.pieces);
        };
        jobs.update(self.id, keep, Vec::new())
            .await
            .map(drop)
            .map_err(crate::halt::gone)
    }
}
