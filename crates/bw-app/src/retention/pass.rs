use std::collections::HashSet;
use std::sync::atomic::Ordering;
use std::time::Duration;

use bw_core::ids::JobId;
use bw_core::ports::{Ageing, HistoryEntry};
use bw_core::retention::Retention;
use bw_core::trusted_time::Verdict;

use super::policy_in_effect;
use crate::{AppError, Engine};

/// Kept so a job that keeps failing is reported once for as long as it
/// does.
#[derive(Debug, Default)]
pub(super) struct Failing(HashSet<JobId>);

struct Listing {
    policy: Retention,
    expired: Vec<HistoryEntry>,
}

pub(super) struct Next {
    pub(super) pass_in: Duration,
    pub(super) is_watching: bool,
}

pub(super) async fn sweep(engine: &Engine, failing: &mut Failing) -> Next {
    let every = engine.core.shared.settings.get().retention_pace.every;
    // A failed pass is tried again at the next one.
    let watched = pass(engine, failing).await.ok().flatten();
    Next {
        pass_in: watched.map_or(every, |remaining| every.min(remaining)),
        is_watching: watched.is_some(),
    }
}

pub(super) async fn mark(engine: &Engine) -> Result<bool, AppError> {
    let (verdict, _) = engine.core.shared.jobs.observe_time().await?;
    Ok(matches!(verdict, Verdict::Pending(_)))
}

async fn pass(engine: &Engine, failing: &mut Failing) -> Result<Option<Duration>, AppError> {
    let jobs = &engine.core.shared.jobs;
    let (verdict, trust) = jobs.observe_time().await?;
    if let Some(ageing) = trust.owed() {
        start_ageing(engine, ageing).await?;
    }
    let policy = policy_in_effect(engine);
    if let Some(cut) = policy.select(verdict).now {
        let expired = jobs.state.history(cut).await?;
        remove_in_batches(engine, &Listing { policy, expired }, failing).await;
    }
    Ok(match verdict {
        Verdict::Trusted(_) => None,
        Verdict::Pending(watch) => Some(watch.remaining),
    })
}

/// A job's own completion time wins where later, so a trusted time that
/// was wrong in the past never makes a job older than its completion says.
pub(super) async fn start_ageing(engine: &Engine, ageing: Ageing) -> Result<(), AppError> {
    let jobs = &engine.core.shared.jobs;
    let batch = engine
        .core
        .shared
        .settings
        .get()
        .retention_pace
        .ageing_batch
        .max(1);
    while !engine.core.is_stopping.load(Ordering::SeqCst) {
        if jobs.start_ageing(ageing, batch).await? < u64::from(batch) {
            return jobs.note_aged(ageing).await;
        }
        tokio::task::yield_now().await;
    }
    Ok(())
}

/// A job that cannot be removed stays listed, so the next pass tries it
/// again.
async fn remove_in_batches(engine: &Engine, listing: &Listing, failing: &mut Failing) {
    let pace = engine.core.shared.settings.get().retention_pace;
    let listed: HashSet<JobId> = listing.expired.iter().map(|entry| entry.job).collect();
    failing.0.retain(|id| listed.contains(id));
    for (index, entry) in listing.expired.iter().enumerate() {
        if index > 0 && index % pace.batch.max(1) == 0 {
            pause(engine, pace.pause).await;
        }
        let is_stopping = engine.core.is_stopping.load(Ordering::SeqCst);
        if is_stopping || policy_in_effect(engine) != listing.policy {
            return;
        }
        let id = entry.job;
        match engine.expire(*entry).await {
            Ok(()) => drop(failing.0.remove(&id)),
            Err(error) if failing.0.insert(id) => engine.warn(format!(
                "history could not remove job {id} ({}); each pass tries again",
                error.logged()
            )),
            // Reported as its failures began; the job stays listed.
            Err(_) => {}
        }
    }
}

async fn pause(engine: &Engine, length: Duration) {
    let wake = &engine.core.retention;
    tokio::select! {
        biased;
        () = engine.core.shared.jobs.clock.sleep(length) => {}
        () = wake.notified() => wake.notify_one(),
    }
}
