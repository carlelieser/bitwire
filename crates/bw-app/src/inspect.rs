//! Read-only use cases: `job.get`, `job.list`, `job.probe`.

use bw_core::ids::{JobId, ResourceId, SourceId};
use bw_core::locator::Locator;
use bw_core::ports::{JobCursor, JobMatch, JobPage, JobQuery, JobRecord, Probe, ProtocolError};
use bw_core::request::{RequestContext, SourceRef};
use bw_core::request_rules;

use crate::{AppError, Engine, fresh};

impl Engine {
    pub async fn job(&self, id: JobId) -> Result<JobRecord, AppError> {
        self.core.shared.jobs.get(id).await
    }

    /// Every job, by position.
    pub async fn jobs(&self) -> Result<Vec<JobRecord>, AppError> {
        Ok(self.core.shared.jobs.state.jobs(None).await?)
    }

    /// A page of the jobs `query` matches, in its order (FEATURES F-3.4).
    pub async fn find_jobs(&self, query: &JobQuery) -> Result<Vec<JobRecord>, AppError> {
        Ok(self.core.shared.jobs.state.find_jobs(query).await?)
    }

    /// The page [`find_jobs`](Self::find_jobs) reads and, without a cursor,
    /// its filter's total, read together.
    pub async fn list_jobs(&self, query: &JobQuery) -> Result<JobPage<JobRecord>, AppError> {
        Ok(self.core.shared.jobs.state.list_jobs(query).await?)
    }

    /// As [`list_jobs`](Self::list_jobs), each job as its id and the key it
    /// sorted at.
    pub async fn list_job_ids(&self, query: &JobQuery) -> Result<JobPage<JobCursor>, AppError> {
        Ok(self.core.shared.jobs.state.list_job_ids(query).await?)
    }

    /// How many jobs `filter` matches in all.
    pub async fn count_jobs(&self, filter: &JobMatch) -> Result<u64, AppError> {
        Ok(self.core.shared.jobs.state.count_jobs(filter).await?)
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
            .ok_or_else(|| AppError::Unsupported(input.to_string()))?;
        let clock = &*shared.jobs.clock;
        let source = SourceRef {
            id: fresh::id(clock, SourceId::from_parts),
            resource: fresh::id(clock, ResourceId::from_parts),
            locator: input,
            state: None,
        };
        let options = shared.settings.get().request_options();
        let probed = protocol.probe(&source, &context, options).await;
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
