use bw_core::bounded::Label;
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
use crate::halt::{gone, protocol_failure};
use crate::jobs::Change;
use crate::plan::Plan;
use crate::{category, log};

impl Attempt<'_> {
    pub(super) async fn store_probe(&self, probe: &Probe, plan: &Plan) -> Result<JobRecord, Halt> {
        let is_resumed = plan.coverage.completed_bytes() > 0;
        let redirected = probe.redirected_to.as_ref().and_then(log::redirected);
        let settings = &self.shared.settings;
        let mut has_moved = false;
        let change = Change {
            event: Event::ProbeSucceeded,
            command: "probe",
            edit: |job: &mut JobRecord| {
                job.content.mime = probe.mime.as_ref().map(|mime| Label::cut(mime.to_string()));
                // The file was named by this attempt's plan only if no
                // probe came before.
                if job.content.has_ranges.is_none() {
                    let media_type = job.content.mime.clone();
                    let was_in = job.placement.category.clone();
                    category::assign(job, &settings.get().categories, media_type.as_deref());
                    has_moved = job.placement.category != was_in;
                }
                job.content.has_ranges = Some(probe.has_ranges);
                job.content.checksums = if job.content.mismatch_restarts > 0 {
                    with_added(&job.content.checksums, &probe.digests)
                } else if is_resumed {
                    with_found(&job.content.checksums, &probe.digests, ChecksumOrigin::Header)
                } else {
                    let found = with_found(&job.content.checksums, &probe.digests, ChecksumOrigin::Header);
                    with_found(&found, &[], ChecksumOrigin::Body)
                };
            },
            extra: vec![response_write(self.id, probe.response.as_ref())],
            notes: redirected.into_iter().collect(),
        };
        let jobs = &self.shared.jobs;
        let stored = jobs.apply_change(self.id, change).await.map_err(gone)?;
        if has_moved {
            jobs.events.publish(DomainEvent::JobUpdated {
                job: self.id,
                has_moved,
            });
        }
        Ok(stored)
    }

    /// The probe's connection is let go as it returns, claiming a place until the
    /// job's own connections get theirs, so the job keeps its turn.
    pub(super) async fn probe(&mut self, remote: &Remote) -> Result<Probe, Halt> {
        let caps = self.shared.caps.for_job(&remote.source, self.id);
        let mut permit = self.probe_permit(&caps).await?;
        let probing = Probing {
            context: &remote.context,
            options: self.shared.settings.get().request_options(),
        };
        let probe = self
            .until_stopped(remote.protocol.probe(&mut permit, probing))
            .await?;
        self.wanting = caps.claim();
        drop(permit);
        if let Err(error) = &probe {
            self.keep_failed_response(error).await?;
        }
        probe.map_err(protocol_failure)
    }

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

    /// A failure with no response clears the stored one, so it is never older
    /// than the last attempt.
    async fn keep_failed_response(&self, error: &ProtocolError) -> Result<(), Halt> {
        let response = match error {
            ProtocolError::Failed(failure) => failure.response.as_deref(),
            ProtocolError::NeedsInput(_) => None,
        };
        let write = response_write(self.id, response);
        self.shared.jobs.commit(vec![write]).await.map_err(gone)
    }
}

fn response_write(job: JobId, response: Option<&ProbeResponse>) -> StateWrite {
    match response {
        Some(response) => StateWrite::PutLastResponse {
            job,
            response: response.clone(),
        },
        None => StateWrite::DeleteLastResponse(job),
    }
}
