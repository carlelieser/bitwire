//! Read-only use cases: `job.get`, `job.list`, `job.probe`.

use bw_core::ids::{JobId, ResourceId, SourceId};
use bw_core::locator::Locator;
use bw_core::ports::{JobCounts, JobCursor, JobPage, JobQuery, JobRecord, Probe, ProtocolError};
use bw_core::request::{RequestContext, SourceRef};
use bw_core::request_rules;

use crate::gateway::Probing;
use crate::{AppError, Engine, fresh, hosts};

impl Engine {
    pub async fn job(&self, id: JobId) -> Result<JobRecord, AppError> {
        self.core.shared.jobs.get(id).await
    }

    /// Every job, by position.
    pub async fn jobs(&self) -> Result<Vec<JobRecord>, AppError> {
        Ok(self.core.shared.jobs.state.jobs(None).await?)
    }

    /// A page of the jobs `query` matches, in its order, and without a
    /// cursor its filter's total, read together (FEATURES F-3.4).
    pub async fn list_jobs(&self, query: &JobQuery) -> Result<JobPage<JobRecord>, AppError> {
        Ok(self.core.shared.jobs.state.list_jobs(query).await?)
    }

    /// As [`list_jobs`](Self::list_jobs), each job as its id and the key it
    /// sorted at.
    pub async fn list_job_ids(&self, query: &JobQuery) -> Result<JobPage<JobCursor>, AppError> {
        Ok(self.core.shared.jobs.state.list_job_ids(query).await?)
    }

    /// How many jobs there are in all, in each state, queue, and category,
    /// read together (FEATURES §5 "Sidebar").
    pub async fn job_counts(&self) -> Result<JobCounts, AppError> {
        Ok(self.core.shared.jobs.state.job_counts().await?)
    }

    /// Whether some adapter can download `input`.
    pub fn accepts(&self, input: &Locator) -> bool {
        self.core.shared.protocol_for_input(input).is_some()
    }

    /// What a download of `input` would be, without adding a job. The
    /// probe carries `context`, refused as `job.add` would refuse it.
    pub async fn probe(&self, input: Locator, context: RequestContext) -> Result<Probe, AppError> {
        request_rules::check(&context).map_err(AppError::RequestOption)?;
        request_rules::check_sent_to(&context, &input).map_err(AppError::RequestOption)?;
        let context = context.bound_to(&input);
        let shared = &self.core.shared;
        let protocol = shared
            .protocol_for_input(&input)
            .ok_or_else(|| AppError::unsupported(&input))?;
        let clock = &*shared.jobs.clock;
        let source = SourceRef {
            id: fresh::id(clock, SourceId::from_parts),
            resource: fresh::id(clock, ResourceId::from_parts),
            locator: input,
            state: None,
        };
        let probing = Probing {
            source: &source,
            context: &context,
            options: shared.settings.get().request_options(),
        };
        let caps = shared.caps.for_host(hosts::key(&source.locator).as_deref());
        let permit = caps.acquire().await;
        let probed = protocol.probe(&permit, probing).await;
        drop(permit);
        protocol.release(source.id);
        match probed {
            Ok(probe) => Ok(probe),
            Err(ProtocolError::Failed(failure)) => Err(AppError::Adapter(failure)),
            Err(ProtocolError::NeedsInput(_)) => {
                Err(AppError::InvalidInput("the source asks for input".to_owned()))
            }
        }
    }
}
