//! The jobs lock held across reads and the writes that follow from them.

use bw_core::ports::StateWrite;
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
    pub async fn commit(&self, writes: Vec<StateWrite>) -> Result<(), AppError> {
        self.jobs.state.commit(writes).await.map_err(AppError::from)
    }
}
