//! Probing the source, once the host's quiet period allows it, and storing
//! what the probe found.

use bw_core::checksum::{ChecksumOrigin, with_added, with_found};
use bw_core::ids::JobId;
use bw_core::job::Event;
use bw_core::ports::{DomainEvent, JobRecord, Probe, ProtocolError, StateWrite};
use bw_core::response::ProbeResponse;

use super::Attempt;
use super::remote::Remote;
use crate::actor::Halt;
use crate::caps::{HostCaps, Permit};
use crate::gateway::Probing;
use crate::halt::protocol_failure;
use crate::hosts;
use crate::jobs::Change;
use crate::plan::Plan;
use crate::retry::Backoff;
use crate::{category, log};

impl Attempt<'_> {
    /// Stores what the probe found and moves the job to `Active`. After a
    /// mismatch restart, the checksums the file failed stay. A body's
    /// digest of the whole file stays while `plan` resumes that file,
    /// which its validator still matches.
    pub(super) async fn store_probe(&self, probe: &Probe, plan: &Plan) -> Result<JobRecord, Halt> {
        let is_resumed = plan.coverage.completed_bytes() > 0;
        let redirected = probe.redirected_to.as_ref().and_then(log::redirected);
        let settings = &self.shared.settings;
        let mut has_moved = false;
        let change = Change {
            event: Event::ProbeSucceeded,
            command: "probe",
            edit: |job: &mut JobRecord| {
                job.mime = probe.mime.as_ref().map(ToString::to_string);
                // The file was named by this attempt's plan only if no
                // probe came before.
                if job.has_ranges.is_none() {
                    let media_type = job.mime.clone();
                    let was_in = job.category.clone();
                    category::assign(job, &settings.get().categories, media_type.as_deref());
                    has_moved = job.category != was_in;
                }
                job.has_ranges = Some(probe.has_ranges);
                job.checksums = if job.mismatch_restarts > 0 {
                    with_added(&job.checksums, &probe.digests)
                } else if is_resumed {
                    with_found(&job.checksums, &probe.digests, ChecksumOrigin::Header)
                } else {
                    let found = with_found(&job.checksums, &probe.digests, ChecksumOrigin::Header);
                    with_found(&found, &[], ChecksumOrigin::Body)
                };
            },
            extra: vec![response_write(self.id, probe.response.as_ref())],
            notes: redirected.into_iter().collect(),
        };
        let jobs = &self.shared.jobs;
        let stored = jobs.apply_change(self.id, change).await.map_err(|_| Halt::Gone)?;
        if has_moved {
            jobs.events.publish(DomainEvent::JobUpdated {
                job: self.id,
                has_moved,
            });
        }
        Ok(stored)
    }

    /// Probes once the host's quiet period is over, waiting in `Waiting`
    /// until then, over a connection the caps allow. The probe lets go of
    /// it as it returns, before the job's own connections wait for theirs.
    /// A `Retry-After` reply quiets the host for every job.
    pub(super) async fn probe(&mut self, remote: &Remote) -> Result<Probe, Halt> {
        let clock = &*self.shared.jobs.clock;
        let caps = self
            .shared
            .caps
            .for_host(hosts::key(&remote.source.locator).as_deref());
        let quiet = caps.quiet().cloned();
        let permit = self.probe_permit(&caps).await?;
        let probing = Probing {
            source: &remote.source,
            context: &remote.context,
            options: self.shared.settings.get().request_options(),
        };
        let probe = self
            .until_stopped(remote.protocol.probe(&permit, probing))
            .await?;
        if let (Err(ProtocolError::Failed(failure)), Some(quiet)) = (&probe, &quiet) {
            let backoff = Backoff::from(&*self.shared.settings.get());
            quiet.hold_back(failure, clock.now(), &backoff);
        }
        // Only now: the next request in line sees the quiet period.
        drop(permit);
        if let Err(error) = &probe {
            self.keep_failed_response(error).await?;
        }
        probe.map_err(protocol_failure)
    }

    /// A place under `caps`, first come, first served, once the host's
    /// quiet period allows; a reply that quieted the host while this
    /// waited sends it back to wait that out. A stop ends either wait.
    async fn probe_permit(&mut self, caps: &HostCaps) -> Result<Permit, Halt> {
        let quiet = caps.quiet().filter(|_| !self.is_quiet_waived);
        loop {
            if let Some(quiet) = quiet {
                self.wait_for_host(quiet).await?;
            }
            let permit = self.until_stopped(caps.acquire()).await?;
            let now = self.shared.jobs.clock.now();
            if quiet.is_none_or(|quiet| quiet.until(now).is_none()) {
                return Ok(permit);
            }
        }
    }

    /// The response that failed the probe replaces the stored one; a failure
    /// with none, such as a refused connection, clears it, so the stored
    /// response is never older than the last attempt.
    async fn keep_failed_response(&self, error: &ProtocolError) -> Result<(), Halt> {
        let response = match error {
            ProtocolError::Failed(failure) => failure.response.as_deref(),
            ProtocolError::NeedsInput(_) => None,
        };
        let write = response_write(self.id, response);
        self.shared.jobs.commit(vec![write]).await.map_err(|_| Halt::Gone)
    }
}

/// Stores `response` as the job's last, or clears it when there is none.
fn response_write(job: JobId, response: Option<&ProbeResponse>) -> StateWrite {
    match response {
        Some(response) => StateWrite::PutLastResponse {
            job,
            response: response.clone(),
        },
        None => StateWrite::DeleteLastResponse(job),
    }
}
