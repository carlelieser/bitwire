use std::time::Duration;

use bw_core::scheduler;
use tokio::sync::watch;

use crate::{AppError, Engine};

const FIRST_RETRY: Duration = Duration::from_secs(1);
const LAST_RETRY: Duration = Duration::from_secs(60);

enum Look {
    Busy,
    Unread(AppError),
    Idle(Duration),
    Never,
}

#[derive(Default)]
struct Streak {
    failures: u32,
}

impl Streak {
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
    /// A job paused, finished, or queued in a paused queue is not work: only a
    /// command moves it on.
    pub async fn has_work(&self) -> Result<bool, AppError> {
        if !self.core.lock_running().is_empty() {
            return Ok(true);
        }
        let state = &self.core.shared.jobs.state;
        let (queues, jobs) = (state.queues().await?, state.jobs(None).await?);
        Ok(scheduler::has_work(&queues, &jobs))
    }

    /// The client count is the last thing it reads, so a caller that counts each
    /// client before it next polls this never sees it complete with one counted.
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

    async fn after_failed_read(&self, streak: &mut Streak, error: &AppError, changes: &mut Changes) {
        if let Some(warning) = streak.fail(error) {
            self.core.warnings.send(warning);
        }
        self.until_changed_within(streak.retry_after(), changes).await;
    }

    async fn until_changed_within(&self, delay: Duration, changes: &mut Changes) -> bool {
        tokio::select! {
            biased;
            () = changes.next() => true,
            () = self.core.shared.jobs.clock.sleep(delay) => false,
        }
    }

    async fn is_still_idle(&self, changes: &Changes) -> bool {
        let has_work = !matches!(self.has_work().await, Ok(false));
        let has_run = changes.activity.has_changed().unwrap_or(true);
        let is_quiet = !has_work && !has_run;
        is_quiet && *changes.clients.borrow() == 0
    }
}

struct Changes {
    clients: watch::Receiver<usize>,
    activity: watch::Receiver<()>,
}

impl Changes {
    async fn until_no_client(&mut self) {
        if self.clients.wait_for(|count| *count == 0).await.is_err() {
            // Nothing counts clients any more, so none can be told apart.
            return std::future::pending().await;
        }
        self.activity.mark_unchanged();
    }

    async fn next(&mut self) {
        tokio::select! {
            biased;
            _ = self.clients.changed() => {}
            _ = self.activity.changed() => {}
        }
    }
}
