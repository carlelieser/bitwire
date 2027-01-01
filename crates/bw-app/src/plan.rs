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
use crate::stored_file::{is_unchanged, remote_changed};
use crate::transfer::Attempt;

pub(crate) struct Plan {
    pub resource: ResourceRecord,
    pub target: TargetPath,
    pub coverage: Coverage,
    pub can_split: bool,
    /// Watched under `Skip`, to stop once a file takes the name.
    pub watched: Option<TargetPath>,
    pub folder_kept: Option<FolderKept>,
}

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
            locator: job.source.input.clone(),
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
                (
                    name,
                    target.map_err(invalid_target)?,
                    job.placement.folder_kept.clone(),
                )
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
        let is_skip = job.placement.conflict.policy == ConflictPolicy::Skip;
        Ok(Plan {
            resource,
            watched: is_skip.then(|| target.clone()),
            target,
            coverage,
            can_split: probe.has_ranges && probe.size.is_some(),
            folder_kept,
        })
    }

    /// Every byte is already on disk, so the source is not probed again.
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
            folder_kept: job.placement.folder_kept.clone(),
        }))
    }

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
        Ok((
            name.to_string_lossy().into_owned(),
            target,
            placed.placement.folder_kept,
        ))
    }

    /// A part it kept stays for a retry once the name is free.
    async fn refuse_known_clash(&self, job: &JobRecord, target: &TargetPath) -> Result<(), Halt> {
        let policy = job.placement.conflict.policy;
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
        if !probe.has_ranges || job.content.completed_bytes == 0 {
            return Ok(None);
        }
        match self.shared.settings.get().on_remote_change {
            RemoteChange::Restart => Ok(None),
            RemoteChange::Fail => Err(remote_changed(stored, probe)),
            RemoteChange::Trust => Ok(Some(stored.id)),
        }
    }

    /// A job saved before it had a segment map resumes from its byte count;
    /// a map that does not fit starts over.
    async fn coverage(
        &self,
        job: &JobRecord,
        size: Option<u64>,
        resume: Option<ResourceId>,
    ) -> Result<Coverage, Halt> {
        let Some(size) = size else {
            return Ok(Coverage::Prefix(
                resume.map_or(0, |_| job.content.completed_bytes),
            ));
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
                map.mark_complete(0..job.content.completed_bytes);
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
            is_renamed = job.source.name != resource.name || job.placement.is_folder_by_category;
            job.source.name.clone_from(&resource.name);
            job.content.total_bytes = resource.size;
            job.content.completed_bytes = completed_bytes;
            if job.placement.is_folder_by_category {
                job.placement.directory = folder;
                job.placement.is_folder_by_category = false;
                job.placement.folder_kept = folder_kept;
            }
        };
        let writes = vec![StateWrite::PutResource(plan.resource.clone())];
        let jobs = &self.shared.jobs;
        let stored = jobs.update(self.id, update, writes).await.map_err(app_failure)?;
        // A job starting shows its name as it goes active; one paused
        // meanwhile sends no later event.
        if is_renamed && stored.status.state != State::Starting {
            let job = self.id;
            jobs.events.publish(DomainEvent::JobUpdated {
                job,
                has_moved: false,
            });
        }
        Ok(())
    }
}

pub(crate) fn name_to_settle(job: &JobRecord, stored: Option<&str>, probe: &Probe) -> Option<String> {
    match stored {
        Some(stored) if job.placement.is_folder_by_category => Some(stored.to_owned()),
        Some(_) => None,
        None => Some(sanitize(
            probe.suggested_name.as_deref().unwrap_or(&job.source.name),
        )),
    }
}

pub(crate) fn too_large(error: &bw_core::segment::SegmentMapError) -> Halt {
    Halt::from(AdapterFailure::new(
        JobErrorKind::Storage,
        Retry::Fatal,
        error.to_string(),
    ))
}
