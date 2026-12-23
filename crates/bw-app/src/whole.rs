//! A batch whose commit is followed by work on disk runs to its end on a
//! task of its own: a call dropped midway, as a stopping server drops its
//! connections, leaves it running, and `Engine::stop` waits for it. Each
//! phase of such a batch that waits, for a transfer, the disk, or the
//! Trash, waits no longer than [`STOP_BOUND`] past a stop, and what is not
//! done by then is left (ARCHITECTURE §2).

use std::future::Future;
use std::sync::atomic::Ordering;
use std::time::Duration;

use bw_core::ids::JobId;

use crate::actor::Stop;
use crate::{AppError, Engine};

/// How long a stop waits for a batch's file work (ARCHITECTURE §2): well
/// within the 5 s a client gives the engine to exit.
pub(crate) const STOP_BOUND: Duration = Duration::from_secs(2);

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

    /// Returns once `STOP_BOUND` has passed since `Engine::stop` was asked,
    /// on the engine's clock; never while no stop is.
    pub(crate) async fn until_stop_bound(&self) {
        let mut asked = self.core.stop_asked.subscribe();
        let Ok(at) = asked.wait_for(Option::is_some).await.map(|at| *at) else {
            return std::future::pending().await;
        };
        let clock = &self.core.shared.jobs.clock;
        let left = at.map_or(Duration::ZERO, |at| {
            (at + STOP_BOUND).saturating_duration_since(clock.now())
        });
        clock.sleep(left).await;
    }

    /// Whether `STOP_BOUND` has passed since `Engine::stop` was asked.
    pub(crate) fn is_past_stop_bound(&self) -> bool {
        let asked = *self.core.stop_asked.borrow();
        let now = self.core.shared.jobs.clock.now();
        asked.is_some_and(|at| now >= at + STOP_BOUND)
    }

    /// `work`'s outcome, or `None` when a stop's bound passed first.
    pub(crate) async fn until_stop<T>(&self, work: impl Future<Output = T>) -> Option<T> {
        tokio::select! {
            biased;
            () = self.until_stop_bound() => None,
            done = work => Some(done),
        }
    }

    /// Stops the job's transfer, if one runs, and waits until it has let go
    /// of its part, or until a stop's bound: the transfer is then left for
    /// `Engine::stop` to wait for.
    pub(crate) async fn halt_until_stop(&self, id: JobId) {
        let Some(mut running) = self.core.take_running(id) else {
            return;
        };
        running.stop.send_replace(Some(Stop::Pause));
        // The transfer's own outcome is moot once it is told to stop.
        if self.until_stop(&mut running.task).await.is_none() {
            self.core.lock_running().insert(id, running);
        }
    }

    /// Returns once no batch runs, and no new one will.
    pub(crate) async fn until_batches_end(&self) {
        drop(self.core.batches.write().await);
    }
}
