//! What an attempt fetches from: the adapter, the source, and the job's
//! request context, opened once per attempt.

use std::sync::Arc;

use bw_core::ports::{JobRecord, ProtocolPort};
use bw_core::request::{RequestContext, SourceRef};

use super::Attempt;
use crate::actor::Halt;
use crate::contexts::FIRST_REVISION;
use crate::halt::{no_adapter, state_failure};

pub(super) struct Remote {
    pub protocol: Arc<dyn ProtocolPort>,
    pub source: SourceRef,
    pub context: RequestContext,
}

impl Attempt<'_> {
    pub(super) async fn remote(&self, job: &JobRecord, source: SourceRef) -> Result<Remote, Halt> {
        let protocol = self.shared.protocol_for(job).ok_or_else(no_adapter)?;
        let state = &self.shared.jobs.state;
        let stored = state.request_context(self.id).await.map_err(state_failure)?;
        let context = match stored {
            Some(sealed) => {
                self.shared
                    .contexts
                    .open(self.id, FIRST_REVISION, &sealed)
                    .await?
            }
            None => RequestContext::default(),
        };
        Ok(Remote {
            protocol,
            source,
            context,
        })
    }
}
