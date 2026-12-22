//! Taking finished jobs out of the history once `history.retention` has run
//! out for them (FEATURES F-3.4). Only `Complete` jobs age: a failed job
//! waits for the person to retry or remove it. A job goes by the same path
//! as a person's removal from history, so its events, sealed context, and
//! search words go with it, and its file stays; the removal cannot be undone.

use std::sync::atomic::Ordering;
use std::sync::{Arc, Weak};
use std::time::Duration;

use bw_core::api::history::{CountExpiredResult, PendingExpiry};
use bw_core::ids::QueueId;
use bw_core::retention::Retention;

use crate::engine::Core;
use crate::{AppError, Engine};

mod pass;
mod trust;

/// How the pass paces itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pace {
    /// How often the pass runs, besides at start and when the setting
    /// changes; the history is within this of its policy.
    pub every: Duration,
    /// The most jobs removed before the pass lets the engine do other work.
    pub batch: usize,
    /// How long the pass waits between batches.
    pub pause: Duration,
}

impl Default for Pace {
    fn default() -> Self {
        Self {
            every: Duration::from_secs(15 * 60),
            batch: 100,
            pause: Duration::from_secs(1),
        }
    }
}

impl Engine {
    pub(crate) fn retention(&self) -> Retention {
        policy_in_effect(self)
    }

    /// How many complete jobs `retention` would remove now, removing none,
    /// by the selection a pass would act on now; and, while a wall clock
    /// reading is watched, how many once it is believed, for the
    /// confirmation of a new policy (FEATURES F-3.4).
    pub async fn count_expired(&self, retention: &str) -> Result<CountExpiredResult, AppError> {
        let policy: Retention = retention.parse().map_err(AppError::Retention)?;
        let jobs = &self.core.shared.jobs;
        let mut trust = trust::current(self).await?;
        let selection = policy.select(trust.observe(jobs.reading()));
        let count = match selection.now {
            Some(cut) => jobs.state.count_history(cut).await?,
            None => 0,
        };
        let pending = match selection.pending {
            Some((cut, remaining)) => Some(PendingExpiry {
                count: jobs.state.count_history(cut).await?,
                remaining_seconds: remaining.as_secs() + u64::from(remaining.subsec_nanos() > 0),
            }),
            None => None,
        };
        Ok(CountExpiredResult { count, pending })
    }

    /// Wakes the pass when the policy is not the one it was.
    pub(crate) fn recheck_retention_if_changed(&self, was: Retention) {
        if self.retention() != was {
            self.core.retention.notify_one();
        }
    }
}

/// Runs the pass at start, every `Pace::every`, and whenever the policy is
/// set; while the wall clock is held, also as the hold ends. Ends as the
/// engine stops, which waits for a pass under way (ARCHITECTURE §2).
pub(crate) async fn run(core: Weak<Core>, default_queue: QueueId) {
    let Some(strong) = core.upgrade() else {
        return;
    };
    let (clock, wake) = (
        Arc::clone(&strong.shared.jobs.clock),
        Arc::clone(&strong.retention),
    );
    drop(strong);
    let mut failing = pass::Failing::default();
    loop {
        let Some(core) = core.upgrade() else {
            return;
        };
        let engine = Engine { core, default_queue };
        let pass = engine.core.retention_pass.lock().await;
        if engine.core.is_stopping.load(Ordering::SeqCst) {
            return;
        }
        let next = pass::sweep(&engine, &mut failing).await;
        drop(pass);
        drop(engine);
        tokio::select! {
            () = clock.sleep(next) => {}
            () = wake.notified() => {}
        }
    }
}

fn policy_in_effect(engine: &Engine) -> Retention {
    engine.core.shared.settings.get().history_retention
}
