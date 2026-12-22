//! Idle exit (ARCHITECTURE §2): an engine with no client and no work for
//! `engine.idle_exit` is done, and the process running it stops it.

use std::time::Duration;

use bw_core::scheduler;
use tokio::sync::watch;

use crate::{AppError, Engine};

/// What the engine has to do while no client is connected.
enum Look {
    /// It has work, or cannot tell: its state could not be read.
    Busy,
    /// It has none, and exits once it has had none for this long.
    Idle(Duration),
    /// It has none, and `engine.idle_exit` is `never`.
    Never,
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
    /// it complete with a client counted.
    pub async fn until_idle(&self, mut clients: watch::Receiver<usize>) {
        let mut activity = self.core.activity.subscribe();
        loop {
            if clients.wait_for(|count| *count == 0).await.is_err() {
                // Nothing counts clients any more, so none can be told apart.
                return std::future::pending().await;
            }
            activity.mark_unchanged();
            let grace = match self.look().await {
                Look::Idle(grace) => grace,
                Look::Busy | Look::Never => {
                    next_change(&mut clients, &mut activity).await;
                    continue;
                }
            };
            tokio::select! {
                biased;
                _ = clients.changed() => continue,
                _ = activity.changed() => continue,
                () = self.core.shared.jobs.clock.sleep(grace) => {}
            }
            if self.is_still_idle(&clients, &activity).await {
                return;
            }
        }
    }

    async fn look(&self) -> Look {
        if !matches!(self.has_work().await, Ok(false)) {
            return Look::Busy;
        }
        match self.core.shared.settings.get().idle_exit {
            Some(grace) => Look::Idle(grace),
            None => Look::Never,
        }
    }

    /// Whether the grace ended with no work, no client, and no run started
    /// or ended since it began; the client count is read last.
    async fn is_still_idle(&self, clients: &watch::Receiver<usize>, activity: &watch::Receiver<()>) -> bool {
        let has_work = !matches!(self.has_work().await, Ok(false));
        let has_run = activity.has_changed().unwrap_or(true);
        let is_quiet = !has_work && !has_run;
        is_quiet && *clients.borrow() == 0
    }
}

/// Waits until a client comes or goes, or a job's run starts or ends.
async fn next_change(clients: &mut watch::Receiver<usize>, activity: &mut watch::Receiver<()>) {
    tokio::select! {
        _ = clients.changed() => {}
        _ = activity.changed() => {}
    }
}
