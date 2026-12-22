//! Erasing a request context row whose secrets are bound to no origin
//! (ARCHITECTURE §5), once it opens: its old ciphertext is replaced under
//! the job's next revision, as `job.update` replaces a row.

use bw_core::ports::{JobRecord, StateWrite};

use crate::AppError;
use crate::engine::Shared;

impl Shared {
    /// Stores `erase`, from [`crate::contexts::Opened`], for `job` as it was
    /// opened, with the revision in the same commit. Nothing is stored when
    /// there is nothing to erase, or when a change since the opening
    /// replaced the row already. The caller does not hold `editing`.
    pub async fn erase_unbound(
        &self,
        job: &JobRecord,
        erase: Option<(u32, StateWrite)>,
    ) -> Result<(), AppError> {
        let Some((revision, write)) = erase else {
            return Ok(());
        };
        let _editing = self.contexts.editing.lock().await;
        let current = self.jobs.get(job.id).await?;
        if current.context_revision != job.context_revision {
            return Ok(());
        }
        let stored = |record: &mut JobRecord| record.context_revision = revision;
        self.jobs.update(job.id, stored, vec![write]).await?;
        Ok(())
    }
}
