//! Read-only use cases: `job.get`, `job.list`, `job.probe`.

use bw_core::ids::{JobId, ResourceId, SourceId};
use bw_core::locator::Locator;
use bw_core::ports::{JobRecord, Probe, ProtocolError};
use bw_core::request::{RequestContext, RequestOptions, SourceRef};

use crate::{AppError, Engine, fresh};

impl Engine {
    pub async fn job(&self, id: JobId) -> Result<JobRecord, AppError> {
        self.core.shared.jobs.get(id).await
    }

    /// Every job, by position.
    pub async fn jobs(&self) -> Result<Vec<JobRecord>, AppError> {
        Ok(self.core.shared.jobs.state.jobs(None).await?)
    }

    /// Jobs whose name or URL has a word starting with every word of `query`.
    pub async fn search(&self, query: &str) -> Result<Vec<JobId>, AppError> {
        Ok(self.core.shared.jobs.state.search(query).await?)
    }

    /// Whether some adapter can download `input`.
    pub fn accepts(&self, input: &Locator) -> bool {
        self.core.shared.protocol_for_input(input).is_some()
    }

    /// What a download of `input` would be, without adding a job.
    pub async fn probe(&self, input: Locator) -> Result<Probe, AppError> {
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
        match protocol
            .probe(&source, &RequestContext::default(), RequestOptions::default())
            .await
        {
            Ok(probe) => Ok(probe),
            Err(ProtocolError::Failed(failure)) => Err(AppError::Adapter(failure)),
            Err(ProtocolError::NeedsInput(_)) => {
                Err(AppError::InvalidInput("the source asks for input".to_owned()))
            }
        }
    }
}
