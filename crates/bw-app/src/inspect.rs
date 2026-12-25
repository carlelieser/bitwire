//! Read-only use cases: `job.get`, `job.list`, `job.probe`.

use std::time::{Duration, Instant};

use bw_core::ids::{JobId, ResourceId, SourceId};
use bw_core::locator::Locator;
use bw_core::ports::{ClockPort, JobCounts, JobCursor, JobPage, JobQuery, JobRecord, Probe, ProtocolError};
use bw_core::request::{RequestContext, SourceRef};
use bw_core::request_rules;

use crate::caps::{HostCaps, Permit, Waiting};
use crate::gateway::Probing;
use crate::retry::wall_after;
use crate::{AppError, Engine, fresh};

/// How long `job.probe` waits for a connection to the host, on the
/// engine's clock, before it answers that the connections are in use.
const PROBE_WAIT: Duration = Duration::from_secs(5);

impl Engine {
    pub async fn job(&self, id: JobId) -> Result<JobRecord, AppError> {
        self.core.shared.jobs.get(id).await
    }

    /// Every job, by position.
    pub async fn jobs(&self) -> Result<Vec<JobRecord>, AppError> {
        let jobs = &self.core.shared.jobs;
        Ok(jobs.overlaid(jobs.state.jobs(None).await?))
    }

    /// A page of the jobs `query` matches, in its order, and without a
    /// cursor its filter's total, read together (FEATURES F-3.4).
    pub async fn list_jobs(&self, query: &JobQuery) -> Result<JobPage<JobRecord>, AppError> {
        let jobs = &self.core.shared.jobs;
        let mut page = jobs.state.list_jobs(query).await?;
        page.items = jobs.overlaid(page.items);
        Ok(page)
    }

    /// As [`list_jobs`](Self::list_jobs), each job as its id and the key it
    /// sorted at.
    pub async fn list_job_ids(&self, query: &JobQuery) -> Result<JobPage<JobCursor>, AppError> {
        Ok(self.core.shared.jobs.state.list_job_ids(query).await?)
    }

    /// For each of `ids`, how many leading characters tell that job apart
    /// from every other job.
    pub async fn id_prefix_lengths(&self, ids: &[JobId]) -> Result<Vec<usize>, AppError> {
        Ok(self.core.shared.jobs.state.id_prefix_lengths(ids).await?)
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
    /// probe carries `context`, refused as `job.add` would refuse it, and
    /// waits for a connection the host's caps allow at most
    /// [`PROBE_WAIT`]; past it the connections are in use, and while the
    /// host is quiet it is busy.
    pub async fn probe(&self, input: Locator, context: RequestContext) -> Result<Probe, AppError> {
        request_rules::check(&context).map_err(AppError::RequestOption)?;
        request_rules::check_sent_to(&context, &input).map_err(AppError::RequestOption)?;
        let context = context.bound_to(&input);
        AppError::check_target(&input)?;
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
            context: &context,
            options: shared.settings.get().request_options(),
        };
        let mut permit = probe_permit(clock, &shared.caps.for_source(&source)).await?;
        let probed = protocol.probe(&mut permit, probing).await;
        drop(permit);
        protocol.release(source.id);
        match probed {
            Ok(probe) => Ok(probe),
            Err(ProtocolError::Failed(failure)) => Err(AppError::Adapter(failure.for_reply())),
            Err(ProtocolError::NeedsInput(_)) => {
                Err(AppError::InvalidInput("the source asks for input".to_owned()))
            }
        }
    }
}

/// A connection for `job.probe` under `caps`, first come, first served,
/// waiting at most [`PROBE_WAIT`] on the engine's clock, and none while the
/// host is quiet: before the wait, as a reply quiets it during the wait,
/// or after it.
async fn probe_permit(clock: &dyn ClockPort, caps: &HostCaps) -> Result<Permit, AppError> {
    let busy = |until: Instant| {
        let delay = until.saturating_duration_since(clock.now());
        AppError::HostBusy(wall_after(clock, delay))
    };
    if let Some(until) = caps.quiet_until(clock.now()) {
        return Err(busy(until));
    }
    let waiting = Waiting::default();
    let permit = tokio::select! {
        biased;
        until = caps.quieted() => return Err(busy(until)),
        permit = caps.acquire_noting(waiting.clone()) => permit,
        () = clock.sleep(PROBE_WAIT) => return Err(AppError::ConnectionsInUse(waiting.limit())),
    };
    if let Some(until) = caps.quiet_until(clock.now()) {
        return Err(busy(until));
    }
    Ok(permit)
}
