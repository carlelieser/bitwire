//! A job's request options after `job.add` (ARCHITECTURE §9.2): reading
//! them back for `job.get`, `job.update` replacing or clearing them, and
//! `job.refreshSource` keeping them bound to their origin.
//! A change is stored sealed under a fresh nonce and applies from the
//! job's next attempt.

use std::fmt;

use bw_core::ids::JobId;
use bw_core::locator::Locator;
use bw_core::ports::{JobRecord, StateErrorKind, StateWrite};
use bw_core::request::{Credentials, Referrer, RequestContext, Secret};
use bw_core::request_rules::{self, RequestField, RequestRefusal};
use bw_core::response::ProbeResponse;

use crate::contexts::Opened;
use crate::settings::PER_JOB;
use crate::{AppError, Engine, link_logins};

/// What `job.update` does to a job's request options, and what a `job.add`
/// entry does to the shared ones; `None` keeps one,
/// `Some(None)` and an empty header list remove it. `Debug` names the
/// options it changes, never a value.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct RequestChange {
    pub headers: Option<Vec<(String, Secret)>>,
    pub cookies: Option<Option<Secret>>,
    pub user_agent: Option<Option<String>>,
    pub referrer: Option<Option<Referrer>>,
    pub credentials: Option<Option<Credentials>>,
}

impl fmt::Debug for RequestChange {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("RequestChange")
            .field("headers", &self.headers.as_ref().map(Vec::len))
            .field("cookies", &self.cookies.as_ref().map(Option::is_some))
            .field("user_agent", &self.user_agent.as_ref().map(Option::is_some))
            .field("referrer", &self.referrer.as_ref().map(Option::is_some))
            .field("credentials", &self.credentials.as_ref().map(Option::is_some))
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
            credentials: self.credentials.clone().flatten(),
            ..RequestContext::default()
        }
    }

    /// Refuses new values the job could not send, before anything changes.
    pub fn check(&self) -> Result<(), RequestRefusal> {
        request_rules::check(&self.given())
    }

    pub fn apply(self, context: &mut RequestContext) {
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
        if let Some(credentials) = self.credentials {
            context.credentials = credentials;
        }
    }
}

/// Refuses a per-job connection count outside `connections.per_job`'s range.
/// The per-host and total caps still bound the job.
pub fn check_connections(count: Option<u16>) -> Result<(), RequestRefusal> {
    match count {
        Some(count) if !PER_JOB.contains(&count) => {
            let reason = format!("connections must be {} to {}", PER_JOB.start(), PER_JOB.end());
            Err(RequestRefusal::new(RequestField::MaxConnections, reason))
        }
        _ => Ok(()),
    }
}

impl Engine {
    /// The job's request options; empty when it has none. Reading stored
    /// ones needs the key, so a lost or locked keychain refuses this.
    /// A row whose secrets are bound to no origin is erased as it opens.
    pub async fn request_context(&self, id: JobId) -> Result<RequestContext, AppError> {
        let job = self.job(id).await?;
        let Some(opened) = self.opened(&job).await? else {
            return Ok(RequestContext::default());
        };
        self.core.shared.erase_unbound(&job, opened.erase).await?;
        Ok(opened.context)
    }

    /// The status and headers of the job's last probe. A stored value that
    /// no longer decodes reads as absent, and the engine says so among its
    /// warnings.
    pub async fn last_response(&self, id: JobId) -> Result<Option<ProbeResponse>, AppError> {
        self.job(id).await?;
        match self.core.shared.jobs.state.last_response(id).await {
            Err(error) if error.kind == StateErrorKind::Corrupt => {
                let warning = format!(
                    "the last response of job {id} is unreadable ({}) and is ignored",
                    error.kind.name()
                );
                // No log writer listening is no reason to fail the read.
                let _ = self.core.warnings.send(warning);
                Ok(None)
            }
            read => read.map_err(AppError::from),
        }
    }

    /// The job's context, opened only under the revision stored with it,
    /// for a caller that holds `editing` and stores it again, which erases
    /// a row whose secrets are bound to no origin.
    async fn stored_context(&self, job: &JobRecord) -> Result<RequestContext, AppError> {
        let opened = self.opened(job).await?;
        Ok(opened.map(|opened| opened.context).unwrap_or_default())
    }

    async fn opened(&self, job: &JobRecord) -> Result<Option<Opened>, AppError> {
        let shared = &self.core.shared;
        let Some(sealed) = shared.jobs.state.request_context(job.id).await? else {
            return Ok(None);
        };
        let opened = shared.contexts.open(job, &sealed).await;
        opened.map(Some).map_err(AppError::Credentials)
    }

    /// Applies `change` to the job's stored options and checks the whole
    /// result as `job.add` would. Returns what [`Engine::resealed`] does.
    /// The caller holds `editing`.
    pub(crate) async fn changed_context(
        &self,
        job: &JobRecord,
        change: RequestChange,
    ) -> Result<(u32, StateWrite), AppError> {
        let mut context = self.stored_context(job).await?;
        change.apply(&mut context);
        request_rules::check(&context).map_err(AppError::RequestOption)?;
        request_rules::check_sent_to(&context, &job.input).map_err(AppError::RequestOption)?;
        self.resealed(job, &context).await
    }

    /// Refuses `input` as the job's new link while the job holds secrets
    /// bound to another origin; a login its old link still holds counts as
    /// its credentials and moves into the context. Otherwise returns what
    /// [`Engine::resealed`] does with the job on `input`, or nothing when it
    /// has no context to store. The caller holds `editing`.
    pub(crate) async fn moved_context(
        &self,
        job: &JobRecord,
        input: &Locator,
    ) -> Result<Option<(u32, StateWrite)>, AppError> {
        let stored = self.opened(job).await?;
        let login = request_rules::take_login(job.input.clone())
            .ok()
            .and_then(|(_, login)| login);
        if stored.is_none() && login.is_none() {
            return Ok(None);
        }
        let mut context = stored.map(|opened| opened.context).unwrap_or_default();
        if login.is_some() {
            link_logins::adopt(&mut context, login);
            context = context.bound_to(&job.input);
        }
        request_rules::check_moved(&context, input).map_err(AppError::RequestOption)?;
        let moved = JobRecord {
            input: input.clone(),
            ..job.clone()
        };
        self.resealed(&moved, &context).await.map(Some)
    }

    /// The job's next context revision, which the caller stores with the
    /// job in the same commit, and the write that stores `context`: sealed
    /// under that revision and a fresh nonce, bound to the job's link, or
    /// the row removed once nothing is left.
    async fn resealed(
        &self,
        job: &JobRecord,
        context: &RequestContext,
    ) -> Result<(u32, StateWrite), AppError> {
        let revision = job.context_revision.checked_add(1).ok_or_else(|| {
            AppError::InvalidInput("the job's request options cannot change again".to_owned())
        })?;
        if context.is_empty() {
            return Ok((revision, StateWrite::DeleteRequestContext(job.id)));
        }
        let sealed = self.core.shared.contexts.seal(job, revision, context).await?;
        Ok((revision, StateWrite::PutRequestContext { job: job.id, sealed }))
    }
}
