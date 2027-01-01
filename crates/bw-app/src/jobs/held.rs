use bw_core::ports::{DomainEvent, StateWrite};
use tokio::sync::MutexGuard;

use super::Jobs;
use crate::AppError;

/// While held, no other change to a job is stored, so what its holder
/// read stays true until it stores its writes.
pub(crate) struct Held<'a> {
    jobs: &'a Jobs,
    _guard: MutexGuard<'a, ()>,
}

impl Jobs {
    pub async fn hold(&self) -> Held<'_> {
        Held {
            jobs: self,
            _guard: self.lock.lock().await,
        }
    }
}

impl Held<'_> {
    pub async fn commit(&self, writes: Vec<StateWrite>) -> Result<Vec<DomainEvent>, AppError> {
        self.jobs.write(writes).await
    }
}
