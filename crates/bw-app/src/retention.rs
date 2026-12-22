//! Taking finished jobs out of the history once `history.retention` has run
//! out for them (FEATURES F-3.4). Only `Complete` jobs age: a failed job
//! waits for the person to retry or remove it. A job goes by the same path
//! as a person's removal from history, so its events, sealed context, and
//! search words go with it, and its file stays; the removal cannot be undone.

use std::sync::atomic::Ordering;
use std::sync::{Arc, Weak};
use std::time::Duration;

use bw_core::ids::{JobId, QueueId};
use bw_core::job::State;
use bw_core::ports::{HistoryCut, JobRecord, StateWrite};
use bw_core::retention::Retention;
use bw_core::time::Timestamp;
use bw_core::trusted_time::{TrustedTime, Verdict};

use crate::engine::Core;
use crate::jobs::Jobs;
use crate::{AppError, Engine};

/// Where the engine keeps the time it trusted, so a restart does not
/// believe a wall clock that was set forward while it was off.
const SEEN_SETTING: &str = "history.seen";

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

    /// How many complete jobs `retention` would remove now, removing none:
    /// by the time the engine trusts, or the wall clock before it trusts
    /// one, as the confirmation of a new policy shows it (FEATURES F-3.4).
    pub async fn count_expired(&self, retention: &str) -> Result<u64, AppError> {
        let policy: Retention = retention.parse().map_err(AppError::Retention)?;
        let jobs = &self.core.shared.jobs;
        let reading = jobs.reading();
        let trusted = jobs.trust.lock().expect("trust lock").seen(reading.at);
        let Some(cut) = policy.cut(trusted.unwrap_or(reading.wall)) else {
            return Ok(0);
        };
        let expired = jobs.state.history(cut).await?.len();
        Ok(u64::try_from(expired).unwrap_or(u64::MAX))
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
    let mut is_loaded = false;
    loop {
        let Some(core) = core.upgrade() else {
            return;
        };
        let engine = Engine { core, default_queue };
        let pass = engine.core.retention_pass.lock().await;
        if engine.core.is_stopping.load(Ordering::SeqCst) {
            return;
        }
        let next = sweep(&engine, &mut is_loaded).await;
        drop(pass);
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
        let seen = stored_seen(engine).await?;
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
/// in the engine's log and read as none, so the wall clock is watched
/// before it is believed.
async fn stored_seen(engine: &Engine) -> Result<Option<Timestamp>, AppError> {
    let state = &engine.core.shared.jobs.state;
    let Some(stored) = state.setting(SEEN_SETTING).await? else {
        return Ok(None);
    };
    if let Ok(seconds) = stored.parse() {
        return Ok(Some(Timestamp(seconds)));
    }
    engine.warn(format!(
        "history.seen holds {stored:?}, which is not a time; history ages again after an hour of watching the clock"
    ));
    Ok(None)
}

/// Starts the age of the jobs that completed while no time was trusted at
/// `ageing`, then removes those the policy has run out for at `now`. The
/// store hands over only those, and only their id, order, and age.
async fn remove_expired(engine: &Engine, now: Timestamp, ageing: Option<Timestamp>) -> Result<(), AppError> {
    let jobs = &engine.core.shared.jobs;
    if let Some(ageing) = ageing {
        start_ageing(jobs, ageing).await?;
    }
    let policy = policy_in_effect(engine);
    let Some(cut) = policy.cut(now) else {
        return Ok(());
    };
    let expired: Vec<JobId> = jobs
        .state
        .history(cut)
        .await?
        .iter()
        .map(|entry| entry.job)
        .collect();
    remove_in_batches(engine, policy, &expired).await
}

/// Gives each complete job without an ageing start `at`, unless it left
/// the history or completed again meanwhile.
async fn start_ageing(jobs: &Jobs, at: Timestamp) -> Result<(), AppError> {
    for entry in jobs.state.history(HistoryCut::Unaged).await? {
        let start = |stored: &mut JobRecord| {
            if stored.state == State::Complete && stored.completion == Some(entry.completion) {
                stored.ages_from = stored.ages_from.or(Some(at));
            }
        };
        match jobs.update(entry.job, start, Vec::new()).await {
            Ok(_) | Err(AppError::UnknownJob(_)) => {}
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

fn policy_in_effect(engine: &Engine) -> Retention {
    engine.core.shared.settings.get().history_retention
}

/// Removes `expired` a batch at a time, ending before the next job once
/// the policy changes or the engine stops: the pass the change wakes starts
/// over, and the next start's pass takes the rest. A job that cannot be
/// removed is reported and stays listed, so the next pass tries it again.
async fn remove_in_batches(engine: &Engine, policy: Retention, expired: &[JobId]) -> Result<(), AppError> {
    let pace = engine.core.shared.settings.get().retention_pace;
    for (index, id) in expired.iter().enumerate() {
        if index > 0 && index % pace.batch.max(1) == 0 {
            pause(engine, pace.pause).await;
        }
        let is_stopping = engine.core.is_stopping.load(Ordering::SeqCst);
        if is_stopping || policy_in_effect(engine) != policy {
            return Ok(());
        }
        if let Err(error) = engine.expire(*id).await {
            engine.warn(format!(
                "history could not remove job {id}: {error}; the next pass tries again"
            ));
        }
    }
    Ok(())
}

/// Waits `length` between batches, or less once the pass is woken, by a
/// change of policy or a stop, which the loop is then woken for too.
async fn pause(engine: &Engine, length: Duration) {
    let wake = &engine.core.retention;
    tokio::select! {
        () = engine.core.shared.jobs.clock.sleep(length) => {}
        () = wake.notified() => wake.notify_one(),
    }
}
