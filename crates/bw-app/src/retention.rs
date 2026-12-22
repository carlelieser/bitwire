//! Taking finished jobs out of the history once `history.retention` has run
//! out for them (FEATURES F-3.4). Only `Complete` jobs age: a failed job
//! waits for the person to retry or remove it. A job goes by the same path
//! as a person's removal from history, so its events, sealed context, and
//! search words go with it, and its file stays; the removal cannot be undone.

use std::sync::atomic::Ordering;
use std::sync::{Arc, Weak};
use std::time::Duration;

use bw_core::ids::{JobId, QueueId};
use bw_core::job::JobState;
use bw_core::ports::{ClockPort, JobMatch, JobQuery, StateWrite};
use bw_core::retention::{Finished, Retention, trusted};
use bw_core::time::Timestamp;

use crate::engine::Core;
use crate::jobs::Jobs;
use crate::{AppError, Engine};

/// What the engine stores of the time it trusted, so a restart does not
/// believe a wall clock that was set forward while it was off.
const SEEN_SETTING: &str = "history.seen";

/// Finished jobs read at once while looking for the ones that have aged out.
const PAGE: usize = 512;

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

/// The time jobs are aged by, and the moments it was taken from.
struct Trust {
    time: Timestamp,
    at: std::time::Instant,
}

impl Trust {
    /// The last time stored, or the wall clock's when none was.
    async fn load(jobs: &Jobs) -> Result<Self, AppError> {
        let stored = jobs.state.setting(SEEN_SETTING).await?;
        let seen = stored.and_then(|text| text.parse().ok()).map(Timestamp);
        Ok(Self {
            time: seen.unwrap_or_else(|| jobs.clock.wall()),
            at: jobs.clock.now(),
        })
    }

    fn advance(&mut self, clock: &dyn ClockPort) -> Timestamp {
        let now = clock.now();
        self.time = trusted(self.time, now.saturating_duration_since(self.at), clock.wall());
        self.at = now;
        self.time
    }
}

impl Engine {
    pub(crate) fn retention(&self) -> Retention {
        policy_in_effect(self)
    }

    /// Wakes the pass when the policy is not the one it was.
    pub(crate) fn recheck_retention_if_changed(&self, was: Retention) {
        if self.retention() != was {
            self.core.retention.notify_one();
        }
    }
}

/// Runs the pass at start, every `Pace::every`, and whenever the policy is set.
pub(crate) async fn run(core: Weak<Core>, default_queue: QueueId) {
    let Some(strong) = core.upgrade() else {
        return;
    };
    let (clock, wake) = (
        Arc::clone(&strong.shared.jobs.clock),
        Arc::clone(&strong.retention),
    );
    drop(strong);
    let mut trust = None;
    loop {
        let Some(core) = core.upgrade() else {
            return;
        };
        let engine = Engine { core, default_queue };
        // A failed pass is tried again at the next one.
        drop(sweep(&engine, &mut trust).await);
        let every = engine.core.shared.settings.get().retention_pace.every;
        drop(engine);
        tokio::select! {
            () = clock.sleep(every) => {}
            () = wake.notified() => {}
        }
    }
}

async fn sweep(engine: &Engine, trust: &mut Option<Trust>) -> Result<(), AppError> {
    let jobs = &engine.core.shared.jobs;
    let trust = match trust {
        Some(trust) => trust,
        None => trust.insert(Trust::load(jobs).await?),
    };
    let now = trust.advance(&*jobs.clock);
    let seen = StateWrite::PutSetting {
        key: SEEN_SETTING.to_owned(),
        value: now.0.to_string(),
    };
    jobs.commit(vec![seen]).await?;
    let policy = policy_in_effect(engine);
    if policy == Retention::Forever {
        return Ok(());
    }
    let expired = policy.expired(&finished(jobs).await?, now);
    remove_in_batches(engine, policy, &expired).await
}

fn policy_in_effect(engine: &Engine) -> Retention {
    engine.core.shared.settings.get().history_retention
}

/// Every complete job with its time; one without a time never ages.
async fn finished(jobs: &Jobs) -> Result<Vec<Finished>, AppError> {
    let filter = JobMatch {
        states: vec![JobState::Complete],
        ..JobMatch::default()
    };
    let mut query = JobQuery {
        filter,
        after: None,
        limit: PAGE,
    };
    let mut finished = Vec::new();
    loop {
        let page = jobs.state.find_jobs(&query).await?;
        query.after = page.last().map(|job| job.id);
        let is_last = page.len() < PAGE;
        let timed = page.iter().filter_map(|job| Some((job.completed_at?, job.id)));
        finished.extend(timed.map(|(at, job)| Finished { at, job }));
        if is_last {
            return Ok(finished);
        }
    }
}

/// Removes `expired` a batch at a time, stopping when the policy changes
/// or the engine stops: the pass the change wakes starts over.
async fn remove_in_batches(engine: &Engine, policy: Retention, expired: &[JobId]) -> Result<(), AppError> {
    let shared = &engine.core.shared;
    let pace = shared.settings.get().retention_pace;
    let mut batches = expired.chunks(pace.batch.max(1)).peekable();
    while let Some(batch) = batches.next() {
        let is_stopping = engine.core.is_stopping.load(Ordering::SeqCst);
        if is_stopping || policy_in_effect(engine) != policy {
            return Ok(());
        }
        for id in batch {
            engine.expire(*id).await?;
        }
        if batches.peek().is_some() {
            shared.jobs.clock.sleep(pace.pause).await;
        }
    }
    Ok(())
}
