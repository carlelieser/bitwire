use bw_core::ports::{JobRecord, StateWrite};

use crate::AppError;
use crate::engine::Shared;

impl Shared {
    /// The caller does not hold `editing`.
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
        if current.source.context_revision != job.source.context_revision {
            return Ok(());
        }
        let stored = |record: &mut JobRecord| record.source.context_revision = revision;
        self.jobs.update(job.id, stored, vec![write]).await?;
        Ok(())
    }
}
