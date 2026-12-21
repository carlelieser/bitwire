//! The end of an attempt that fetched every range: checkpoint, move the
//! part into place, and run the remaining steps.

use bw_core::job::{Event, JobErrorKind};
use bw_core::path::ConflictPolicy;
use bw_core::ports::{AdapterFailure, Retry};

use super::{Attempt, Prepared};
use crate::actor::Halt;
use crate::halt::{app_failure, storage_halt};
use crate::progress::{Coverage, Progress};

impl Attempt<'_> {
    pub(super) async fn finish(&self, prepared: &Prepared) -> Result<(), Halt> {
        let progress = &prepared.progress;
        if let Coverage::Blocks(map) = progress.coverage()
            && !map.is_complete()
        {
            let message = format!("got {} of {} bytes", map.completed_bytes(), map.size());
            let failure = AdapterFailure::new(JobErrorKind::Network, Retry::Transient, message);
            return Err(self.release(prepared, Halt::from(failure)).await);
        }
        let checkpointer = &self.shared.checkpointer;
        checkpointer.untrack(self.id).await;
        if let Err(error) = checkpointer.checkpoint_one(self.shared, progress).await {
            return Err(self.release(prepared, storage_halt(error)).await);
        }
        self.shared
            .jobs
            .apply(self.id, Event::BytesComplete, "transfer")
            .await
            .map_err(|_| Halt::Gone)?;
        self.place(progress).await
    }

    /// Moves the part into place and runs the remaining steps.
    async fn place(&self, progress: &Progress) -> Result<(), Halt> {
        let jobs = &self.shared.jobs;
        let placed = self
            .shared
            .storage
            .finalize(progress.part, ConflictPolicy::Rename)
            .await
            .map_err(storage_halt)?;
        let final_name = placed
            .as_path()
            .file_name()
            .map(|name| name.to_string_lossy().into_owned());
        if let Some(final_name) = final_name {
            jobs.update(self.id, |job| job.name = final_name, Vec::new())
                .await
                .map_err(app_failure)?;
        }
        for (event, step) in [
            (Event::Verified, "verify"),
            (Event::StepsSucceeded, "post-process"),
        ] {
            jobs.apply(self.id, event, step).await.map_err(|_| Halt::Gone)?;
        }
        Ok(())
    }
}
