//! A job's request options after `job.add` (ARCHITECTURE §9.2): reading
//! them back for `job.get`, and `job.update` replacing or clearing them.
//! A change is stored sealed under a fresh nonce and applies from the
//! job's next attempt.

use std::fmt;

use bw_core::ids::JobId;
use bw_core::ports::StateWrite;
use bw_core::request::{Referrer, RequestContext, Secret};
use bw_core::request_rules::{self, RequestField, RequestRefusal};

use crate::contexts::FIRST_REVISION;
use crate::settings::PER_JOB;
use crate::{AppError, Engine};

/// What `job.update` does to a job's request options; `None` keeps one,
/// `Some(None)` and an empty header list remove it. `Debug` names the
/// options it changes, never a value.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct RequestChange {
    pub headers: Option<Vec<(String, Secret)>>,
    pub cookies: Option<Option<Secret>>,
    pub user_agent: Option<Option<String>>,
    pub referrer: Option<Option<Referrer>>,
}

impl fmt::Debug for RequestChange {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("RequestChange")
            .field("headers", &self.headers.as_ref().map(Vec::len))
            .field("cookies", &self.cookies.as_ref().map(Option::is_some))
            .field("user_agent", &self.user_agent.as_ref().map(Option::is_some))
            .field("referrer", &self.referrer.as_ref().map(Option::is_some))
            .finish()
    }
}

impl RequestChange {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// The new values alone, so they are checked before anything changes.
    fn given(&self) -> RequestContext {
        RequestContext {
            headers: self.headers.clone().unwrap_or_default(),
            cookies: self.cookies.clone().flatten(),
            user_agent: self.user_agent.clone().flatten(),
            referrer: self.referrer.clone().flatten(),
            ..RequestContext::default()
        }
    }

    fn apply(self, context: &mut RequestContext) {
        if let Some(headers) = self.headers {
            context.headers = headers;
        }
        if let Some(cookies) = self.cookies {
            context.cookies = cookies;
        }
        if let Some(user_agent) = self.user_agent {
            context.user_agent = user_agent;
        }
        if let Some(referrer) = self.referrer {
            context.referrer = referrer;
        }
    }
}

/// Refuses a change the job could not send, before anything is stored.
pub(crate) fn check(change: &RequestChange) -> Result<(), AppError> {
    request_rules::check(&change.given()).map_err(AppError::RequestOption)
}

/// Refuses a per-job connection count outside `connections.per_job`'s range.
/// The per-host and total caps still bound the job.
pub(crate) fn check_connections(count: Option<u16>) -> Result<(), AppError> {
    match count {
        Some(count) if !PER_JOB.contains(&count) => Err(AppError::RequestOption(RequestRefusal {
            field: RequestField::MaxConnections,
            reason: format!("connections must be {} to {}", PER_JOB.start(), PER_JOB.end()),
        })),
        _ => Ok(()),
    }
}

impl Engine {
    /// The job's request options; empty when it has none. Reading stored
    /// ones needs the key, so a lost or locked keychain refuses this.
    pub async fn request_context(&self, id: JobId) -> Result<RequestContext, AppError> {
        self.job(id).await?;
        self.stored_context(id).await
    }

    async fn stored_context(&self, id: JobId) -> Result<RequestContext, AppError> {
        let shared = &self.core.shared;
        match shared.jobs.state.request_context(id).await? {
            Some(sealed) => shared
                .contexts
                .open(id, FIRST_REVISION, &sealed)
                .await
                .map_err(AppError::Credentials),
            None => Ok(RequestContext::default()),
        }
    }

    /// Applies `change` to the job's stored options, checks the whole
    /// result as `job.add` would, and returns the write that stores it:
    /// sealed again under a fresh nonce, or the row removed once nothing is
    /// left. The caller holds `editing`.
    pub(crate) async fn changed_context(
        &self,
        id: JobId,
        change: RequestChange,
    ) -> Result<StateWrite, AppError> {
        let mut context = self.stored_context(id).await?;
        change.apply(&mut context);
        request_rules::check(&context).map_err(AppError::RequestOption)?;
        if context == RequestContext::default() {
            return Ok(StateWrite::DeleteRequestContext(id));
        }
        let sealed = self.core.shared.contexts.seal(id, FIRST_REVISION, &context).await?;
        Ok(StateWrite::PutRequestContext { job: id, sealed })
    }
}
