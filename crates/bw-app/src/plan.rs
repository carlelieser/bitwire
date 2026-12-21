//! Deciding what an attempt fetches: the resource, its target, and which
//! bytes a previous attempt already left on disk.

use bw_core::filename::sanitize;
use bw_core::ids::{ResourceId, SourceId};
use bw_core::job::JobErrorKind;
use bw_core::path::TargetPath;
use bw_core::ports::{AdapterFailure, JobRecord, Probe, ResourceRecord, Retry, StateWrite};
use bw_core::request::SourceRef;
use bw_core::segment::SegmentMap;

use crate::actor::Halt;
use crate::fresh;
use crate::halt::{app_failure, invalid_target, state_failure};
use crate::progress::Coverage;
use crate::transfer::Attempt;

/// What this attempt downloads and where.
pub(crate) struct Plan {
    pub resource: ResourceRecord,
    pub target: TargetPath,
    /// The bytes already on disk.
    pub coverage: Coverage,
    pub can_split: bool,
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
        let is_unchanged = stored.as_ref().is_some_and(|stored| {
            stored.validator.is_some() && stored.validator == probe.validator && stored.size == probe.size
        });
        let can_resume = is_unchanged && probe.has_ranges;
        let coverage = self.coverage(job, probe.size, can_resume.then_some(id)).await?;
        let file_name = stored
            .map(|stored| stored.name)
            .unwrap_or_else(|| sanitize(probe.suggested_name.as_deref().unwrap_or(&job.name)));
        let target = self.shared.target(job, &file_name).map_err(invalid_target)?;
        let resource = ResourceRecord {
            id,
            job: self.id,
            name: file_name,
            size: probe.size,
            validator: probe.validator.clone(),
        };
        Ok(Plan {
            resource,
            target,
            coverage,
            can_split: probe.has_ranges && probe.size.is_some(),
        })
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
        let update = |job: &mut JobRecord| {
            job.name.clone_from(&resource.name);
            job.total_bytes = resource.size;
            job.completed_bytes = completed_bytes;
        };
        let writes = vec![StateWrite::PutResource(plan.resource.clone())];
        self.shared
            .jobs
            .update(self.id, update, writes)
            .await
            .map_err(app_failure)?;
        Ok(())
    }
}

fn too_large(error: &bw_core::segment::SegmentMapError) -> Halt {
    Halt::from(AdapterFailure::new(
        JobErrorKind::Storage,
        Retry::Fatal,
        error.to_string(),
    ))
}
