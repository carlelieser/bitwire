//! One retention pass: ages the history by the trusted time and removes
//! the jobs the policy has run out for, a batch at a time.

use std::sync::atomic::Ordering;
use std::time::Duration;

use bw_core::ids::JobId;
use bw_core::job::State;
use bw_core::ports::{HistoryCut, JobRecord, StateWrite};
use bw_core::retention::Retention;
use bw_core::time::Timestamp;
use bw_core::trusted_time::{TrustedTime, Verdict};

use super::{SEEN_SETTING, policy_in_effect};
use crate::jobs::Jobs;
use crate::{AppError, Engine};

/// Runs one pass, and says how long until the next.
pub(super) async fn sweep(engine: &Engine, is_loaded: &mut bool) -> Duration {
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
