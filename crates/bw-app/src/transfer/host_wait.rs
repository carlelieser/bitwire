//! Waiting out a host's quiet period before the probe, in `Waiting` with the
//! time the period ends (ARCHITECTURE §5.1).

use bw_core::job::Event;
use bw_core::log::LogEvent;
use bw_core::ports::JobRecord;

use super::Attempt;
use crate::actor::Halt;
use crate::jobs::Change;
use crate::log;
use crate::quiet::HostQuiet;
use crate::retry::wall_after;

impl Attempt<'_> {
    /// Returns once no quiet period is in force. A job that had to wait
    /// shows as `Waiting` until then; a later reply that extends the period
    /// moves the time it reports.
    pub(super) async fn wait_for_host(&mut self, quiet: &HostQuiet) -> Result<(), Halt> {
        let jobs = &self.shared.jobs;
        let clock = &*jobs.clock;
        let mut is_waiting = false;
        while let Some(until) = quiet.until(clock.now()) {
            let delay = until.saturating_duration_since(clock.now());
            let retry_at = wall_after(clock, delay);
            if is_waiting {
                let edit = |job: &mut JobRecord| job.retry_at = Some(retry_at);
                jobs.update(self.id, edit, Vec::new())
                    .await
                    .map_err(|_| Halt::Gone)?;
            } else {
                let busy = LogEvent::HostBusy { retry_at: retry_at.0 };
                let change = Change {
                    event: Event::Stalled,
                    command: "host quiet",
                    edit: |job: &mut JobRecord| job.retry_at = Some(retry_at),
                    extra: vec![log::note(clock, self.id, busy)],
                };
                jobs.apply_change(self.id, change).await.map_err(|_| Halt::Gone)?;
                is_waiting = true;
            }
            self.until_stopped(clock.sleep(delay)).await?;
        }
        if is_waiting {
            jobs.apply(self.id, Event::WaitEnded, "host quiet")
                .await
                .map_err(|_| Halt::Gone)?;
        }
        Ok(())
    }
}
