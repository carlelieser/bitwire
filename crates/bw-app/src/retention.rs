//! Taking finished jobs out of the history once `history.retention` has run
//! out for them (FEATURES F-3.4). Only `Complete` jobs age: a failed job
//! waits for the person to retry or remove it. A job goes by the same path
//! as a person's removal from history, so its events, sealed context, and
//! search words go with it, and its file stays; the removal cannot be undone.

use std::sync::atomic::Ordering;
use std::sync::{Arc, Weak};
use std::time::Duration;

use bw_core::ids::{JobId, QueueId};
use bw_core::job::{JobState, State};
use bw_core::ports::{DomainEvent, EngineNotice, JobMatch, JobQuery, JobRecord, StateWrite};
use bw_core::retention::{Finished, Retention};
use bw_core::time::Timestamp;
use bw_core::trusted_time::{TrustedTime, Verdict};

use crate::engine::Core;
use crate::jobs::Jobs;
use crate::{AppError, Engine};

/// Where the engine keeps the time it trusted, so a restart does not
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

/// Runs the pass at start, every `Pace::every`, and whenever the policy is
/// set; while the wall clock is held, also as the hold ends.
pub(crate) async fn run(core: Weak<Core>, default_queue: QueueId) {
    let Some(strong) = core.upgrade() else {
        return;
    };
    let (clock, wake) = (
        Arc::clone(&strong.shared.jobs.clock),
        Arc::clone(&strong.retention),
    );
    drop(strong);
    let mut is_loaded = false;
    loop {
        let Some(core) = core.upgrade() else {
            return;
        };
        let engine = Engine { core, default_queue };
        let next = sweep(&engine, &mut is_loaded).await;
        drop(engine);
        tokio::select! {
            () = clock.sleep(next) => {}
            () = wake.notified() => {}
        }
    }
}

/// Runs one pass, and says how long until the next.
async fn sweep(engine: &Engine, is_loaded: &mut bool) -> Duration {
    let every = engine.core.shared.settings.get().retention_pace.every;
    // A failed pass is tried again at the next one.
    match pass(engine, is_loaded).await {
        Ok(Some(held)) => every.min(held),
        Ok(None) | Err(_) => every,
    }
}

/// Ages the history by the trusted time, if there is one; otherwise says
/// how long the wall clock is still held.
async fn pass(engine: &Engine, is_loaded: &mut bool) -> Result<Option<Duration>, AppError> {
    let jobs = &engine.core.shared.jobs;
    if !*is_loaded {
        let seen = stored_seen(jobs).await?;
        *jobs.trust.lock().expect("trust lock") = TrustedTime::starting_from(seen, jobs.clock.since_boot());
        *is_loaded = true;
    }
    let now = jobs.reading();
    let (verdict, seen, ageing) = {
        let mut trust = jobs.trust.lock().expect("trust lock");
        (trust.observe(now), trust.seen(now.at), trust.ageing_start(now))
    };
    if let Some(seen) = seen {
        let value = seen.0.to_string();
        let key = SEEN_SETTING.to_owned();
        jobs.commit(vec![StateWrite::PutSetting { key, value }]).await?;
    }
    match verdict {
        Verdict::Trusted(at) => remove_expired(engine, at, ageing).await.map(|()| None),
        Verdict::Held { until } => Ok(Some(until.saturating_sub(now.at))),
    }
}

/// The time last trusted, as stored. Text that is not a time is reported
/// and read as none, so the wall clock is watched before it is believed.
async fn stored_seen(jobs: &Jobs) -> Result<Option<Timestamp>, AppError> {
    let Some(stored) = jobs.state.setting(SEEN_SETTING).await? else {
        return Ok(None);
    };
    if let Ok(seconds) = stored.parse() {
        return Ok(Some(Timestamp(seconds)));
    }
    let notice = EngineNotice::UnreadableSeen { stored };
    jobs.events.publish(DomainEvent::Notice(notice));
    Ok(None)
}

/// Starts the age of the jobs that completed while no time was trusted at
/// `ageing`, then removes those the policy has run out for at `now`.
async fn remove_expired(engine: &Engine, now: Timestamp, ageing: Option<Timestamp>) -> Result<(), AppError> {
    let jobs = &engine.core.shared.jobs;
    let mut complete = complete_jobs(jobs).await?;
    if let Some(ageing) = ageing {
        start_ageing(jobs, &mut complete, ageing).await?;
    }
    let policy = policy_in_effect(engine);
    if policy == Retention::Forever {
        return Ok(());
    }
    let expired = policy.expired(&finished(&complete), now);
    remove_in_batches(engine, policy, &expired).await
}

/// Gives each complete job without an ageing start `at`, unless it left
/// the history or completed again meanwhile.
async fn start_ageing(jobs: &Jobs, complete: &mut [JobRecord], at: Timestamp) -> Result<(), AppError> {
    for job in complete.iter_mut().filter(|job| job.ages_from.is_none()) {
        let completion = job.completion;
        let started = jobs
            .update(
                job.id,
                |stored| {
                    if stored.state == State::Complete && stored.completion == completion {
                        stored.ages_from = stored.ages_from.or(Some(at));
                    }
                },
                Vec::new(),
            )
            .await;
        match started {
            Ok(stored) => job.ages_from = stored.ages_from,
            Err(AppError::UnknownJob(_)) => {}
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

/// Every complete job with its place in the completion order and when it
/// started to age; one without a place never ages.
fn finished(complete: &[JobRecord]) -> Vec<Finished> {
    let placed = complete.iter().filter_map(|job| {
        Some(Finished {
            ages_from: job.ages_from?,
            completion: job.completion?,
            job: job.id,
        })
    });
    placed.collect()
}

fn policy_in_effect(engine: &Engine) -> Retention {
    engine.core.shared.settings.get().history_retention
}

async fn complete_jobs(jobs: &Jobs) -> Result<Vec<JobRecord>, AppError> {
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
        finished.extend(page);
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
