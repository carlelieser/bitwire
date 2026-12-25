//! Idle exit (ARCHITECTURE §2): an engine with no client and no work for
//! `engine.idle_exit` is done, and the process running it stops it.

use std::time::Duration;

use bw_core::scheduler;
use tokio::sync::watch;

use crate::{AppError, Engine};

/// How long after a failed read of its state the engine looks again; each
/// failure in a row doubles it, up to [`LAST_RETRY`].
const FIRST_RETRY: Duration = Duration::from_secs(1);
const LAST_RETRY: Duration = Duration::from_secs(60);

/// What the engine has to do while no client is connected.
enum Look {
    /// It has work.
    Busy,
    /// Its state could not be read, so it cannot tell.
    Unread(AppError),
    /// It has none, and exits once it has had none for this long.
    Idle(Duration),
    /// It has none, and `engine.idle_exit` is `never`.
    Never,
}

/// Failed reads of the engine's state in a row.
#[derive(Default)]
struct Streak {
    failures: u32,
}

impl Streak {
    /// Counts `error`, and returns the warning to log for the first in a row.
    fn fail(&mut self, error: &AppError) -> Option<String> {
        self.failures = self.failures.saturating_add(1);
        let warning = format!(
            "can't read the engine's state to tell whether it is idle ({})",
            error.logged()
        );
        (self.failures == 1).then_some(warning)
    }

    fn retry_after(&self) -> Duration {
        let doublings = self.failures.saturating_sub(1);
        FIRST_RETRY
            .saturating_mul(2_u32.saturating_pow(doublings))
            .min(LAST_RETRY)
    }
}

impl Engine {
    /// Whether any job holds a slot or would get one, or a job's run has
    /// yet to let go of its part. A job paused, finished, or queued in a
    /// paused queue is not work: only a command moves it on.
    pub async fn has_work(&self) -> Result<bool, AppError> {
        if !self.core.lock_running().is_empty() {
            return Ok(true);
        }
        let state = &self.core.shared.jobs.state;
        let (queues, jobs) = (state.queues().await?, state.jobs(None).await?);
        Ok(scheduler::has_work(&queues, &jobs))
    }

    /// Completes once the engine has had no client and no work for
    /// `engine.idle_exit` on its clock; never while it is `never`.
    /// `clients` counts the connected clients. A client counted, or a
    /// job's run started or ended, while it waits starts the wait over.
    /// The count is the last thing it reads before it completes, so a
    /// caller that counts each client before it next polls this never sees
    /// it complete with a client counted. A failed read of the state is
    /// tried again after a growing delay, and logged once per streak.
    pub async fn until_idle(&self, clients: watch::Receiver<usize>) {
        let mut changes = Changes {
            clients,
            activity: self.core.activity.subscribe(),
        };
        let mut streak = Streak::default();
        loop {
            changes.until_no_client().await;
            let look = self.look().await;
            if !matches!(look, Look::Unread(_)) {
                streak = Streak::default();
            }
            let grace = match look {
                Look::Idle(grace) => grace,
                Look::Unread(error) => {
                    self.after_failed_read(&mut streak, &error, &mut changes).await;
                    continue;
                }
                Look::Busy | Look::Never => {
                    changes.next().await;
                    continue;
                }
            };
            if self.until_changed_within(grace, &mut changes).await {
                continue;
            }
            if self.is_still_idle(&changes).await {
                return;
            }
        }
    }

    async fn look(&self) -> Look {
        match self.has_work().await {
            Err(error) => Look::Unread(error),
            Ok(true) => Look::Busy,
            Ok(false) => match self.core.shared.settings.get().idle_exit {
                Some(grace) => Look::Idle(grace),
                None => Look::Never,
            },
        }
    }

    /// Counts `error` in `streak`, logs the first of a streak, and waits
    /// out the streak's delay unless a change comes first.
    async fn after_failed_read(&self, streak: &mut Streak, error: &AppError, changes: &mut Changes) {
        if let Some(warning) = streak.fail(error) {
            // No log writer listening is no reason to stop looking.
            let _ = self.core.warnings.send(warning);
        }
        self.until_changed_within(streak.retry_after(), changes).await;
    }

    /// Waits `delay` on the engine's clock; whether a client came or went,
    /// or a job's run started or ended, first.
    async fn until_changed_within(&self, delay: Duration, changes: &mut Changes) -> bool {
        tokio::select! {
            biased;
            () = changes.next() => true,
            () = self.core.shared.jobs.clock.sleep(delay) => false,
        }
    }

    /// Whether the grace ended with no work, no client, and no run started
    /// or ended since it began; the client count is read last.
    async fn is_still_idle(&self, changes: &Changes) -> bool {
        let has_work = !matches!(self.has_work().await, Ok(false));
        let has_run = changes.activity.has_changed().unwrap_or(true);
        let is_quiet = !has_work && !has_run;
        is_quiet && *changes.clients.borrow() == 0
    }
}

/// What starts the idle wait over: the client count, and job runs.
struct Changes {
    clients: watch::Receiver<usize>,
    activity: watch::Receiver<()>,
}

impl Changes {
    /// Once no client is counted, with the runs seen so far marked seen.
    async fn until_no_client(&mut self) {
        if self.clients.wait_for(|count| *count == 0).await.is_err() {
            // Nothing counts clients any more, so none can be told apart.
            return std::future::pending().await;
        }
        self.activity.mark_unchanged();
    }

    /// Once a client comes or goes, or a job's run starts or ends.
    async fn next(&mut self) {
        tokio::select! {
            biased;
            _ = self.clients.changed() => {}
            _ = self.activity.changed() => {}
        }
    }
}
