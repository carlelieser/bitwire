//! One retention pass: ages the history by the trusted time and removes
//! the jobs the policy has run out for, a batch at a time.

use std::collections::HashSet;
use std::sync::atomic::Ordering;
use std::time::Duration;

use bw_core::ids::JobId;
use bw_core::job::State;
use bw_core::ports::{HistoryCut, HistoryEntry, JobRecord};
use bw_core::retention::Retention;
use bw_core::time::Timestamp;
use bw_core::trusted_time::Verdict;

use super::{policy_in_effect, trust};
use crate::jobs::Jobs;
use crate::{AppError, Engine};

/// The jobs the pass could not remove at their last try, so a job that
/// keeps failing is reported once for as long as it does.
#[derive(Debug, Default)]
pub(super) struct Failing(HashSet<JobId>);

/// The jobs past a policy, as one pass listed them.
struct Listing {
    policy: Retention,
    expired: Vec<HistoryEntry>,
}

/// When the pass after one is due, and whether a reading is watched.
pub(super) struct Next {
    pub(super) pass_in: Duration,
    pub(super) is_watching: bool,
}

/// Runs one pass, and says when the next is due.
pub(super) async fn sweep(engine: &Engine, failing: &mut Failing) -> Next {
    let every = engine.core.shared.settings.get().retention_pace.every;
    // A failed pass is tried again at the next one.
    let watched = pass(engine, failing).await.ok().flatten();
    Next {
        pass_in: watched.map_or(every, |remaining| every.min(remaining)),
        is_watching: watched.is_some(),
    }
}

/// Takes in the wall clock between passes and stores the belief it
/// leaves, which is not a pass: says whether a reading is still watched.
pub(super) async fn mark(engine: &Engine) -> Result<bool, AppError> {
    let now = engine.core.shared.jobs.reading();
    let (verdict, _) = trust::observe(engine, now).await?;
    Ok(matches!(verdict, Verdict::Pending(_)))
}

/// Starts the age of the jobs that completed while no time was trusted,
/// once one is, then removes those the policy has run out for; says how
/// long a reading ahead is still watched. The store hands over only the
/// jobs past the policy, and only their id, order, and age.
async fn pass(engine: &Engine, failing: &mut Failing) -> Result<Option<Duration>, AppError> {
    let jobs = &engine.core.shared.jobs;
    let now = jobs.reading();
    let (verdict, trust) = trust::observe(engine, now).await?;
    if let Some(ageing) = trust.ageing_start(now) {
        start_ageing(jobs, ageing).await?;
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

/// Gives each complete job without an ageing start `at`, or its own
/// completion time where that is later, unless it left the history or
/// completed again meanwhile: a trusted time that was wrong in the past
/// never makes a job older than its completion time says.
async fn start_ageing(jobs: &Jobs, at: Timestamp) -> Result<(), AppError> {
    for entry in jobs.state.history(HistoryCut::Unaged).await? {
        let start = |stored: &mut JobRecord| {
            if stored.state == State::Complete && stored.completion == Some(entry.completion) {
                let start = stored.completed_at.map_or(at, |completed| completed.max(at));
                stored.ages_from = stored.ages_from.or(Some(start));
            }
        };
        match jobs.update(entry.job, start, Vec::new()).await {
            Ok(_) | Err(AppError::UnknownJob(_)) => {}
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

/// Removes the listed jobs a batch at a time, ending before the next job
/// once the policy changes or the engine stops: the pass the change wakes
/// starts over, and the next start's pass takes the rest. A job that cannot
/// be removed stays listed, so the next pass tries it again; it is reported
/// as it starts failing, and again only once it was removed or left the
/// listing in between.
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
                "history could not remove job {id}: {error}; each pass tries again"
            )),
            // Reported as its failures began; the job stays listed.
            Err(_) => {}
        }
    }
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
