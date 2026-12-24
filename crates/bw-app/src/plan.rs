//! Deciding what an attempt fetches: the resource, its target, and which
//! bytes a previous attempt already left on disk.

use std::path::Path;

use bw_core::api::settings::RemoteChange;
use bw_core::category::FolderKept;
use bw_core::filename::sanitize;
use bw_core::ids::{ResourceId, SourceId};
use bw_core::job::{JobErrorKind, State};
use bw_core::path::{ConflictPolicy, TargetPath};
use bw_core::ports::{AdapterFailure, DomainEvent, JobRecord, Probe, ResourceRecord, Retry, StateWrite};
use bw_core::request::SourceRef;
use bw_core::segment::SegmentMap;

use crate::actor::Halt;
use crate::fresh;
use crate::halt::{app_failure, file_exists, invalid_target, state_failure, storage_halt};
use crate::progress::Coverage;
use crate::transfer::Attempt;

/// What this attempt downloads and where.
pub(crate) struct Plan {
    pub resource: ResourceRecord,
    pub target: TargetPath,
    /// The bytes already on disk.
    pub coverage: Coverage,
    pub can_split: bool,
    /// The name a job under `Skip` checks while it fetches, to stop once a
    /// file takes it.
    pub watched: Option<TargetPath>,
    /// Why category sorting left the job in its folder, if it did.
    pub folder_kept: Option<FolderKept>,
}

/// What a previous attempt left: the resource as stored, and its id.
pub(crate) struct Previous {
    resource: Option<ResourceRecord>,
    id: ResourceId,
}

impl Attempt<'_> {
    pub(super) async fn source(&self, job: &JobRecord) -> Result<(Previous, SourceRef), Halt> {
        let stored = self
            .shared
            .jobs
            .state
            .resources(self.id)
            .await
            .map_err(state_failure)?;
        let clock = &*self.shared.jobs.clock;
        let resource = stored.into_iter().next();
        let id = resource.as_ref().map_or_else(
            || fresh::id(clock, ResourceId::from_parts),
            |resource| resource.id,
        );
        let source = SourceRef {
            id: fresh::id(clock, SourceId::from_parts),
            resource: id,
            locator: job.input.clone(),
            state: None,
        };
        Ok((Previous { resource, id }, source))
    }

    pub(super) async fn plan(
        &self,
        job: &JobRecord,
        previous: Previous,
        probe: &Probe,
    ) -> Result<Plan, Halt> {
        let Previous { resource: stored, id } = previous;
        let resume = self.resume_with(stored.as_ref(), job, probe)?;
        let coverage = self.coverage(job, probe.size, resume).await?;
        let stored_name = stored.map(|stored| stored.name);
        let (file_name, target, folder_kept) = match name_to_settle(job, stored_name.as_deref(), probe) {
            Some(wanted) => self.free_name(job, &wanted, probe).await?,
            None => {
                let name = stored_name.unwrap_or_default();
                let target = self.shared.target(job, &name);
                (name, target.map_err(invalid_target)?, job.folder_kept.clone())
            }
        };
        self.refuse_known_clash(job, &target).await?;
        let coverage = self.trusted(coverage, &target, probe.size).await?;
        let resource = ResourceRecord {
            id,
            job: self.id,
            name: file_name,
            size: probe.size,
            validator: probe.validator.clone(),
        };
        let is_skip = job.conflict.policy == ConflictPolicy::Skip;
        Ok(Plan {
            resource,
            watched: is_skip.then(|| target.clone()),
            target,
            coverage,
            can_split: probe.has_ranges && probe.size.is_some(),
            folder_kept,
        })
    }

    /// The plan for a job whose every byte is already on disk, as when it
    /// was paused or the engine stopped while it verified: nothing is
    /// fetched, so the source is not probed again.
    pub(super) async fn downloaded(
        &self,
        job: &JobRecord,
        previous: &Previous,
    ) -> Result<Option<Plan>, Halt> {
        let Some(resource) = previous.resource.clone() else {
            return Ok(None);
        };
        let Some(size) = resource.size else {
            return Ok(None);
        };
        let state = &self.shared.jobs.state;
        let stored = state.segment_map(resource.id).await.map_err(state_failure)?;
        let map = stored.and_then(|bytes| SegmentMap::decode(size, &bytes).ok());
        let Some(map) = map.filter(SegmentMap::is_complete) else {
            return Ok(None);
        };
        let target = self.shared.target(job, &resource.name).map_err(invalid_target)?;
        if !self.has_part_of(&target, size).await? {
            return Ok(None);
        }
        Ok(Some(Plan {
            resource,
            target,
            coverage: Coverage::Blocks(map),
            can_split: false,
            watched: None,
            folder_kept: job.folder_kept.clone(),
        }))
    }

    /// The name a job's file takes in the folder it goes to: `wanted`,
    /// numbered when a file or another job holds it; and why sorting kept
    /// the job's folder, if it did.
    async fn free_name(
        &self,
        job: &JobRecord,
        wanted: &str,
        probe: &Probe,
    ) -> Result<(String, TargetPath, Option<FolderKept>), Halt> {
        let placed = self.shared.placed(job, wanted, probe);
        let target = self
            .shared
            .free_target(&placed, wanted)
            .await
            .map_err(invalid_target)?;
        let name = target.as_path().file_name().unwrap_or_default();
        Ok((name.to_string_lossy().into_owned(), target, placed.folder_kept))
    }

    /// Fails a job under `Skip` or `Fail` whose name a file has, before it
    /// fetches; a part it kept stays for a retry once the name is free.
    async fn refuse_known_clash(&self, job: &JobRecord, target: &TargetPath) -> Result<(), Halt> {
        let policy = job.conflict.policy;
        if !matches!(policy, ConflictPolicy::Skip | ConflictPolicy::Fail) {
            return Ok(());
        }
        let is_taken = self.shared.storage.exists(target).await.map_err(storage_halt)?;
        if is_taken {
            Err(file_exists(policy))
        } else {
            Ok(())
        }
    }

    /// The stored resource whose bytes this attempt reuses, or `None` when
    /// it fetches the whole file again. A file the probe cannot confirm
    /// follows `resume.on_remote_change` (ARCHITECTURE §7.3).
    fn resume_with(
        &self,
        stored: Option<&ResourceRecord>,
        job: &JobRecord,
        probe: &Probe,
    ) -> Result<Option<ResourceId>, Halt> {
        let Some(stored) = stored else {
            return Ok(None);
        };
        if is_unchanged(stored, probe) {
            return Ok(probe.has_ranges.then_some(stored.id));
        }
        // A source without ranges cannot resume, and a job without stored
        // bytes has nothing for the setting to protect; both fetch anew.
        if !probe.has_ranges || job.completed_bytes == 0 {
            return Ok(None);
        }
        match self.shared.settings.get().on_remote_change {
            RemoteChange::Restart => Ok(None),
            RemoteChange::Fail => Err(remote_changed(stored, probe)),
            RemoteChange::Trust => Ok(Some(stored.id)),
        }
    }

    /// What is on disk when resuming `resume`: the stored segment map, or
    /// the byte count of a job saved before it had one. A map that does not
    /// fit starts over.
    async fn coverage(
        &self,
        job: &JobRecord,
        size: Option<u64>,
        resume: Option<ResourceId>,
    ) -> Result<Coverage, Halt> {
        let Some(size) = size else {
            return Ok(Coverage::Prefix(resume.map_or(0, |_| job.completed_bytes)));
        };
        let mut map = SegmentMap::new(size).map_err(|error| too_large(&error))?;
        let Some(id) = resume else {
            return Ok(Coverage::Blocks(map));
        };
        let stored = self
            .shared
            .jobs
            .state
            .segment_map(id)
            .await
            .map_err(state_failure)?;
        match stored.map(|bytes| SegmentMap::decode(size, &bytes)) {
            Some(Ok(saved)) => Ok(Coverage::Blocks(saved)),
            Some(Err(_)) => Ok(Coverage::Blocks(map)),
            None => {
                map.mark_complete(0..job.completed_bytes);
                Ok(Coverage::Blocks(map))
            }
        }
    }

    pub(super) async fn record(&self, plan: &Plan) -> Result<(), Halt> {
        let resource = plan.resource.clone();
        let completed_bytes = plan.coverage.completed_bytes();
        let folder = plan.target.as_path().parent().map(Path::to_path_buf);
        let folder_kept = plan.folder_kept.clone();
        let mut is_renamed = false;
        let update = |job: &mut JobRecord| {
            is_renamed = job.name != resource.name || job.is_folder_by_category;
            job.name.clone_from(&resource.name);
            job.total_bytes = resource.size;
            job.completed_bytes = completed_bytes;
            if job.is_folder_by_category {
                job.directory = folder;
                job.is_folder_by_category = false;
                job.folder_kept = folder_kept;
            }
        };
        let writes = vec![StateWrite::PutResource(plan.resource.clone())];
        let jobs = &self.shared.jobs;
        let stored = jobs.update(self.id, update, writes).await.map_err(app_failure)?;
        // A job starting shows its name as it goes active; one paused
        // meanwhile sends no later event.
        if is_renamed && stored.state != State::Starting {
            let job = self.id;
            jobs.events.publish(DomainEvent::JobUpdated {
                job,
                has_moved: false,
            });
        }
        Ok(())
    }
}

/// The name a job's plan settles after its probe, numbering it around the
/// other jobs: the probe's for a job without a stored name, its stored one
/// while category sorting may still move its folder; `None` keeps the
/// stored name where it is.
pub(crate) fn name_to_settle(job: &JobRecord, stored: Option<&str>, probe: &Probe) -> Option<String> {
    match stored {
        Some(stored) if job.is_folder_by_category => Some(stored.to_owned()),
        Some(_) => None,
        None => Some(sanitize(probe.suggested_name.as_deref().unwrap_or(&job.name))),
    }
}

pub(crate) fn too_large(error: &bw_core::segment::SegmentMapError) -> Halt {
    Halt::from(AdapterFailure::new(
        JobErrorKind::Storage,
        Retry::Fatal,
        error.to_string(),
    ))
}

/// Whether the probe confirms the stored file: a validator on both sides
/// that matches, and the same size.
fn is_unchanged(stored: &ResourceRecord, probe: &Probe) -> bool {
    stored.validator.is_some() && stored.validator == probe.validator && stored.size == probe.size
}

/// The failure for a stored file the probe does not confirm.
fn remote_changed(stored: &ResourceRecord, probe: &Probe) -> Halt {
    let is_different = stored.size != probe.size
        || matches!(
            (&stored.validator, &probe.validator),
            (Some(saved), Some(current)) if saved != current
        );
    let reason = if is_different {
        "the file changed on the server"
    } else {
        "the file cannot be verified against the server"
    };
    Halt::from(AdapterFailure::new(
        JobErrorKind::RemoteChanged,
        Retry::Fatal,
        reason,
    ))
}
