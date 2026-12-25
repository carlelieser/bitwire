//! Taking finished jobs out of the history once `history.retention` has run
//! out for them (FEATURES F-3.4). Only `Complete` jobs age: a failed job
//! waits for the person to retry or remove it. A job goes by the same path
//! as a person's removal from history, so its events, sealed context, and
//! search words go with it, and its file stays; the removal cannot be undone.

use std::sync::atomic::Ordering;
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use bw_core::api::history::{CountExpiredResult, PendingExpiry};
use bw_core::ids::QueueId;
use bw_core::retention::Retention;

use crate::engine::Core;
use crate::{AppError, Engine};

mod pass;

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
    /// The most jobs one write starts ageing, between which a stop ends
    /// the pass.
    pub ageing_batch: u32,
    /// How often, between passes while a wall clock reading is watched,
    /// the engine stores the running time watched, so a crash loses at
    /// most this much of it.
    pub mark: Duration,
}

impl Default for Pace {
    fn default() -> Self {
        Self {
            every: Duration::from_secs(15 * 60),
            batch: 100,
            pause: Duration::from_secs(1),
            ageing_batch: 10_000,
            mark: Duration::from_secs(60),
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
        let mut trust = jobs.belief().await?;
        let completions = jobs.last_completion().await?;
        let verdict = trust.observe(jobs.noted_reading().await?, completions);
        // The ageing starts owed are written first, as the pass writes them
        // before it removes: counted unwritten, the jobs they start would
        // be missed. Each is a start the belief's rules give for this
        // reading, so writing it from this copy ages no job sooner.
        if let Some(ageing) = trust.owed() {
            pass::start_ageing(self, ageing).await?;
        }
        let selection = policy.select(verdict);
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

    /// Takes in the wall clock and stores the belief it leaves, as the
    /// engine stops; the caller holds the pass lock. One that cannot be
    /// stored leaves the last pass's or mark's, so the next start watches
    /// for longer.
    pub(crate) async fn note_the_time(&self) {
        if let Err(error) = pass::mark(self).await {
            self.warn(format!(
                "history could not store the time as the engine stopped ({})",
                error.logged()
            ));
        }
    }

    /// Wakes the pass when the policy is not the one it was.
    pub(crate) fn recheck_retention_if_changed(&self, was: Retention) {
        if self.retention() != was {
            self.core.retention.notify_one();
        }
    }
}

/// Runs the pass at start, every `Pace::every`, and whenever the policy is
/// set; while the wall clock is held, also as the hold ends, and stores the
/// running time watched every `Pace::mark` between. Ends as the engine
/// stops, which waits for a pass under way (ARCHITECTURE §2).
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
    let mut turn = Turn {
        due: clock.now(),
        is_watching: false,
    };
    loop {
        let Some(core) = core.upgrade() else {
            return;
        };
        let engine = Engine { core, default_queue };
        let pass = engine.core.retention_pass.lock().await;
        if engine.core.is_stopping.load(Ordering::SeqCst) {
            return;
        }
        turn = take_turn(&engine, turn, &mut failing).await;
        let wait = turn.wait(&engine);
        drop(pass);
        drop(engine);
        tokio::select! {
            () = clock.sleep(wait) => {}
            () = wake.notified() => turn.due = clock.now(),
        }
    }
}

/// When the next pass is due, and whether a reading is watched meanwhile.
#[derive(Clone, Copy)]
struct Turn {
    due: Instant,
    is_watching: bool,
}

impl Turn {
    /// How long until the next pass, or the next mark while watching.
    fn wait(self, engine: &Engine) -> Duration {
        let left = self
            .due
            .saturating_duration_since(engine.core.shared.jobs.clock.now());
        let mark = engine.core.shared.settings.get().retention_pace.mark;
        if self.is_watching { left.min(mark) } else { left }
    }
}

/// Runs the pass once it is due; before, stores the running time watched,
/// and runs the pass at once should that have the reading believed.
async fn take_turn(engine: &Engine, turn: Turn, failing: &mut pass::Failing) -> Turn {
    let clock = &engine.core.shared.jobs.clock;
    // A mark that fails is made again at the next.
    let is_early = clock.now() < turn.due;
    if is_early && pass::mark(engine).await.unwrap_or(true) {
        return turn;
    }
    let next = pass::sweep(engine, failing).await;
    Turn {
        due: clock.now() + next.pass_in,
        is_watching: next.is_watching,
    }
}

fn policy_in_effect(engine: &Engine) -> Retention {
    engine.core.shared.settings.get().history_retention
}
