//! The origin an opened context's secrets are bound to (ARCHITECTURE §5).
//! A row sealed before contexts kept their origin is bound to the job's
//! link only when the job's whole log shows the link never changed;
//! otherwise its secrets are dropped, never sent, until `job.update` gives
//! them again.

use bw_core::job::JobErrorKind;
use bw_core::log::{JobLog, LogEvent};
use bw_core::ports::{AdapterFailure, JobRecord, Retry};
use bw_core::request::RequestContext;

use super::Contexts;

impl Contexts {
    pub(super) async fn bound(
        &self,
        job: &JobRecord,
        context: RequestContext,
    ) -> Result<RequestContext, AdapterFailure> {
        if context.origin.is_some() || !context.holds_secrets() {
            return Ok(context);
        }
        let read = self
            .keys
            .state
            .job_with_log(job.id, None)
            .await
            .map_err(|error| {
                let message = format!("the log of job {} cannot be read: {error}", job.id);
                AdapterFailure::new(JobErrorKind::Storage, Retry::Fatal, message)
            })?;
        if read.is_some_and(|(_, log)| is_link_unchanged(&log)) {
            return Ok(context.bound_to(&job.input));
        }
        Ok(context.without_secrets())
    }
}

/// Whether `log` reaches back to the job's add and holds no new link.
fn is_link_unchanged(log: &JobLog) -> bool {
    let mut events = log.entries.iter().map(|logged| &logged.entry.event);
    let is_whole = !log.has_earlier && events.next() == Some(&LogEvent::Added);
    is_whole && !events.any(|event| *event == LogEvent::LinkUpdated)
}
