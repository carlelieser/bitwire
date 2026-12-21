//! What an attempt's connections learn about the server's `Content-Digest`,
//! kept on the job once they stop (ARCHITECTURE §7.6).

use std::sync::Arc;

use bw_core::checksum::{Checksum, ChecksumScope};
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

    /// Stores what the connections learned: that the job ignores
    /// `Content-Digest`, and the piece checksums that explain why.
    pub(super) async fn keep_learned(&self, range_checks: &RangeChecks) -> Result<(), Halt> {
        let jobs = &self.shared.jobs;
        let job = jobs.get(self.id).await.map_err(|_| Halt::Gone)?;
        let Some(learned) = range_checks.learned(&job) else {
            return Ok(());
        };
        let keep = |job: &mut JobRecord| {
            job.ignores_content_digest = learned.is_ignored;
            job.checksums = with_pieces(&job.checksums, learned.pieces);
        };
        jobs.update(self.id, keep, Vec::new())
            .await
            .map(drop)
            .map_err(|_| Halt::Gone)
    }
}

/// `checksums` with `pieces`, each replacing one of the same range and
/// algorithm.
fn with_pieces(checksums: &[Checksum], pieces: Vec<Checksum>) -> Vec<Checksum> {
    let is_replaced = |checksum: &Checksum| {
        let is_piece = matches!(checksum.scope, ChecksumScope::Range(_));
        is_piece
            && pieces
                .iter()
                .any(|piece| piece.scope == checksum.scope && piece.algorithm == checksum.algorithm)
    };
    let kept: Vec<Checksum> = checksums
        .iter()
        .filter(|checksum| !is_replaced(checksum))
        .cloned()
        .collect();
    kept.into_iter().chain(pieces).collect()
}
