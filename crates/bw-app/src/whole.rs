//! A batch whose commit is followed by work on disk runs to its end on a
//! task of its own: a call dropped midway, as a stopping server drops its
//! connections, leaves it running, and `Engine::stop` waits for it, so a
//! stop finds such a batch done or not begun (ARCHITECTURE §2).

use std::future::Future;
use std::sync::atomic::Ordering;

use crate::{AppError, Engine};

impl Engine {
    /// Runs `work` on its own task, unless the engine is stopping.
    pub(crate) async fn whole<T, W, F>(&self, work: W) -> Result<T, AppError>
    where
        T: Send + 'static,
        W: FnOnce(Engine) -> F + Send + 'static,
        F: Future<Output = Result<T, AppError>> + Send + 'static,
    {
        let engine = self.clone();
        let task = tokio::spawn(async move {
            let _running = engine.core.batches.read().await;
            if engine.core.is_stopping.load(Ordering::SeqCst) {
                return Err(AppError::Stopping);
            }
            work(engine.clone()).await
        });
        match task.await.map_err(tokio::task::JoinError::try_into_panic) {
            Ok(outcome) => outcome,
            Err(Ok(panic)) => std::panic::resume_unwind(panic),
            // Cancelled only as the runtime shuts down.
            Err(Err(_)) => Err(AppError::Stopping),
        }
    }

    /// Returns once no batch runs, and no new one will.
    pub(crate) async fn until_batches_end(&self) {
        drop(self.core.batches.write().await);
    }
}
