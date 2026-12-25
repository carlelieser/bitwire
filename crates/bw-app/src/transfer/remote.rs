//! What an attempt fetches from: the adapter, the source, and the job's
//! request context and connection limit, read once per attempt.

use bw_core::ports::JobRecord;
use bw_core::request::{RequestContext, SourceRef};

use super::Attempt;
use crate::actor::Halt;
use crate::gateway::Gateway;
use crate::halt::{app_failure, no_adapter, state_failure};

pub(super) struct Remote {
    pub protocol: Gateway,
    pub source: SourceRef,
    pub context: RequestContext,
    /// The job's own connection limit, if it has one.
    pub max_connections: Option<usize>,
    /// A private download, whose host learns nothing from it.
    pub is_private: bool,
}

impl Attempt<'_> {
    /// What the attempt sends. Opening the context may wait on the
    /// keychain, so a pause or stop ends that wait. A row whose secrets
    /// are bound to no origin is erased as it opens.
    pub(super) async fn remote(&mut self, job: &JobRecord, source: SourceRef) -> Result<Remote, Halt> {
        let protocol = self.shared.protocol_for(job).ok_or_else(no_adapter)?;
        let state = &self.shared.jobs.state;
        let stored = state.request_context(self.id).await.map_err(state_failure)?;
        let context = match stored {
            Some(sealed) => {
                let shared = self.shared;
                let opened = self.until_stopped(shared.contexts.open(job, &sealed)).await??;
                let erasing = shared.erase_unbound(job, opened.erase);
                self.until_stopped(erasing).await?.map_err(app_failure)?;
                opened.context
            }
            None => RequestContext::default(),
        };
        Ok(Remote {
            protocol,
            source,
            context,
            max_connections: job.max_connections.map(usize::from),
            is_private: job.is_private_download,
        })
    }
}
