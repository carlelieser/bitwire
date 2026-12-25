//! Commands on failed and finished jobs (F-3.2, F-7.3): retry, retry from
//! scratch, a new link for an expired one, and forgetting a job.

use bw_core::checksum::ChecksumScope;
use bw_core::ids::JobId;
use bw_core::job::Event;
use bw_core::locator::Locator;
use bw_core::ports::{JobRecord, StateWrite};
use bw_core::request_rules;
use bw_core::segment::SegmentMap;
use bw_core::text_bounds;
use bw_core::torrent::PieceSet;

use crate::bulk::{self, Bulk};
use crate::jobs::{self, Change};
use crate::{AppError, Engine, link_logins};

/// The command `refresh_source` serves, as its refusals name it.
const COMMAND: &str = "job.refreshSource";

impl Engine {
    /// Queues a failed job again. With `is_restart`, its progress is
    /// dropped and every byte is fetched again (Re-download), so what an
    /// earlier verification found no longer counts, and the server's
    /// `Content-Digest` is checked again.
    pub async fn retry(&self, id: JobId, is_restart: bool) -> Result<JobRecord, AppError> {
        self.core.shared.jobs.unless_removing(id, "job.retry").await?;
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

    /// Retries the jobs of `ids` that failed, as [`Engine::retry`] does;
    /// skips the rest (§9.2).
    pub async fn retry_jobs(&self, ids: &[JobId], is_restart: bool) -> Result<Bulk<JobRecord>, AppError> {
        let shared = &self.core.shared;
        let retried = bulk::run(ids, self.batching(), |batch| async move {
            let mut changes = Vec::with_capacity(batch.len());
            for id in batch {
                let extra = if is_restart {
                    self.empty_maps(*id).await?
                } else {
                    Vec::new()
                };
                let change = Change {
                    event: Event::Retry,
                    command: "job.retry",
                    edit: move |job: &mut JobRecord| retried(job, is_restart),
                    extra,
                    notes: Vec::new(),
                };
                changes.push((*id, change));
            }
            let retried = shared.jobs.apply_many(changes).await?;
            retried
                .done
                .iter()
                .for_each(|job| shared.caps.waive_quiet(job.id));
            Ok(retried)
        });
        let retried = retried.await?;
        self.core.kick();
        Ok(retried)
    }

    /// Replaces a failed job's link and queues it again; its progress stays
    /// when the new link serves the same file (ARCHITECTURE §7.3). A link
    /// on another origin is refused while the job holds secrets, which stay
    /// bound to the origin they were given for (§9.2). Refusals come in
    /// §9.2's order: the input, the job, its state, then its context. A
    /// login the old link still holds counts as the job's credentials and
    /// moves into its context.
    pub async fn refresh_source(&self, id: JobId, input: Locator) -> Result<JobRecord, AppError> {
        self.core
            .shared
            .jobs
            .unless_removing(id, "job.refreshSource")
            .await?;
        self.check_new_link(&input)?;
        let _editing = self.core.shared.contexts.editing.lock().await;
        let job = self.job(id).await?;
        jobs::allowed(&job, Event::RefreshSource, COMMAND)?;
        if crate::torrent::hashes_of(&job.input).is_some() {
            let reason = "a torrent job's link names its torrent and cannot be replaced";
            return Err(AppError::InvalidInput(reason.to_owned()));
        }
        let moved = self.moved_context(&job, &input).await?;
        let had_login = job.input.has_login();
        let revision = moved.as_ref().map(|(revision, _)| *revision);
        let change = Change {
            event: Event::RefreshSource,
            command: COMMAND,
            edit: |job: &mut JobRecord| {
                job.input = input;
                job.context_revision = revision.unwrap_or(job.context_revision);
            },
            extra: moved
                .into_iter()
                .map(|(_, write)| write)
                .chain([StateWrite::DeleteLastResponse(id)])
                .chain(had_login.then(link_logins::scrub::owed_mark))
                .collect(),
            notes: Vec::new(),
        };
        let job = self.core.shared.jobs.apply_change(id, change).await?;
        if had_login {
            // The old link with its login stays in the store's files, and
            // in the copies taken before migrations, until they are
            // overwritten (A-164).
            link_logins::scrub::settle_or_owe(&self.core.shared).await;
        }
        self.core.kick();
        Ok(job)
    }

    /// Refuses a link that holds a login, or that no adapter takes.
    fn check_new_link(&self, input: &Locator) -> Result<(), AppError> {
        text_bounds::check_input(input).map_err(AppError::TooLong)?;
        if !matches!(request_rules::take_login(input.clone()), Ok((_, None))) {
            let reason = "the new link must not hold a user name or password; give them as credentials";
            return Err(AppError::InvalidInput(reason.to_owned()));
        }
        AppError::check_target(input)?;
        if self.core.shared.protocol_for_input(input).is_none() {
            return Err(AppError::unsupported(input));
        }
        Ok(())
    }

    /// Removes the job for good, then overwrites what the store kept of it,
    /// so its link and name cannot be recovered (F-7.3).
    pub async fn forget(&self, id: JobId) -> Result<(), AppError> {
        self.remove_for_good(id).await?;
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
        // A torrent's pieces are fetched and hashed again; its selection
        // and the totals it sent and received stay.
        if let Some(mut progress) = self.core.shared.jobs.state.torrent_progress(id).await? {
            progress.have = PieceSet::empty(progress.have.len());
            writes.push(StateWrite::PutTorrentProgress {
                job: id,
                progress: Box::new(progress),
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
