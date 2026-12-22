//! Commands on failed and finished jobs (F-3.2, F-7.3): retry, retry from
//! scratch, a new link for an expired one, and forgetting a job.

use bw_core::checksum::ChecksumScope;
use bw_core::ids::JobId;
use bw_core::job::Event;
use bw_core::locator::Locator;
use bw_core::ports::{JobRecord, StateWrite};
use bw_core::request_rules::{self, RequestField, RequestRefusal};
use bw_core::segment::SegmentMap;

use crate::jobs::Change;
use crate::{AppError, Data, Engine, link_logins};

impl Engine {
    /// Queues a failed job again. With `is_restart`, its progress is
    /// dropped and every byte is fetched again (Re-download), so what an
    /// earlier verification found no longer counts, and the server's
    /// `Content-Digest` is checked again.
    pub async fn retry(&self, id: JobId, is_restart: bool) -> Result<JobRecord, AppError> {
        let extra = if is_restart {
            self.empty_maps(id).await?
        } else {
            Vec::new()
        };
        let change = Change {
            event: Event::Retry,
            command: "job.retry",
            edit: |job: &mut JobRecord| retried(job, is_restart),
            extra,
            notes: Vec::new(),
        };
        let job = self.core.shared.jobs.apply_change(id, change).await?;
        self.core.shared.caps.waive_quiet(id);
        self.core.kick();
        Ok(job)
    }

    /// Replaces a failed job's link and queues it again; its progress stays
    /// when the new link serves the same file (ARCHITECTURE §7.3).
    pub async fn refresh_source(&self, id: JobId, input: Locator) -> Result<JobRecord, AppError> {
        if !matches!(request_rules::take_login(input.clone()), Ok((_, None))) {
            let reason = "the new link must not hold a user name or password; give them as credentials";
            return Err(AppError::InvalidInput(reason.to_owned()));
        }
        if self.core.shared.protocol_for_input(&input).is_none() {
            return Err(AppError::Unsupported(input.to_string()));
        }
        // Held to the change, so no credentials are set between the check
        // and the new link.
        let _editing = self.core.shared.contexts.editing.lock().await;
        let job = self.core.shared.jobs.get(id).await?;
        if job.input.origin() != input.origin()
            && link_logins::holds_credentials(&self.core.shared, &job).await?
        {
            let reason =
                "the job's credentials may not go to another site; the new link must keep its origin";
            return Err(AppError::RequestOption(RequestRefusal::new(
                RequestField::Credentials,
                reason,
            )));
        }
        let change = Change {
            event: Event::RefreshSource,
            command: "job.refreshSource",
            edit: |job: &mut JobRecord| job.input = input,
            extra: Vec::new(),
            notes: Vec::new(),
        };
        let job = self.core.shared.jobs.apply_change(id, change).await?;
        self.core.kick();
        Ok(job)
    }

    /// Removes the job for good, then overwrites what the store kept of it,
    /// so its link and name cannot be recovered (F-7.3).
    pub async fn forget(&self, id: JobId) -> Result<(), AppError> {
        drop(self.remove(id, Data::KeepFinished).await?);
        self.core.shared.jobs.state.purge().await?;
        Ok(())
    }

    /// An empty segment map for each of the job's sized resources.
    async fn empty_maps(&self, id: JobId) -> Result<Vec<StateWrite>, AppError> {
        let resources = self.core.shared.jobs.state.resources(id).await?;
        let mut writes = Vec::new();
        for resource in resources {
            let Some(size) = resource.size else {
                continue;
            };
            let map = SegmentMap::new(size).map_err(|error| AppError::InvalidInput(error.to_string()))?;
            writes.push(StateWrite::PutSegmentMap {
                resource: resource.id,
                map: map.encode(),
            });
        }
        Ok(writes)
    }
}

/// `job` as a retry leaves it. A piece checksum that failed goes, since its
/// bytes are fetched and checked again; one the job ignores stays, to say
/// why, until Re-download checks the server's digests again.
fn retried(job: &mut JobRecord, is_restart: bool) {
    if is_restart {
        job.completed_bytes = 0;
        job.elapsed_seconds = 0;
        job.mismatch_restarts = 0;
        job.ignores_content_digest = false;
        for checksum in &mut job.checksums {
            checksum.actual = None;
            checksum.verified_at = None;
        }
    }
    if !job.ignores_content_digest {
        job.checksums
            .retain(|checksum| checksum.scope == ChecksumScope::WholeFile);
    }
}
