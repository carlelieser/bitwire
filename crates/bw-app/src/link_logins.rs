//! A job added before a link's user name and password moved into its
//! credentials still holds them in its stored link. Each one moves into the
//! job's sealed context as `job.add` moves them, unless the job has
//! credentials of its own, and leaves the link, in one commit; the store's
//! files are then overwritten so the old link cannot be read back. The
//! copy the store made before its migration is left as it was: it is the
//! old database, kept to restore, and a restored one is moved again. The engine
//! tries every such job once as it opens, and an attempt moves its own job
//! first, so nothing is sent from a link that still holds a login. Until
//! the credential store answers, the login stays only where it already was,
//! the stored link, and every view, event, and message shows the link
//! without it (`Locator`'s `Display`). A login no job could send, such as
//! a user name with a colon, leaves the link and is dropped.

use bw_core::ids::JobId;
use bw_core::ports::{DomainEvent, JobRecord, StateWrite};
use bw_core::request::{Credentials, RequestContext};
use bw_core::request_rules;

use std::sync::Weak;

use crate::AppError;
use crate::engine::{Core, Shared};

/// `login`, a link's own, as `context`'s credentials unless it has some.
pub(crate) fn adopt(context: &mut RequestContext, login: Option<Credentials>) {
    if context.credentials.is_none() {
        context.credentials = login;
    }
}

/// Moves every stored link's login as the engine opens, apart from its
/// start, so a credential store that is slow to answer holds up nothing. A
/// job this pass does not reach is moved by its next attempt.
pub(crate) async fn on_open(core: Weak<Core>) {
    let Some(core) = core.upgrade() else {
        return;
    };
    // Nothing waits on this pass: a job it fails to move fails, or moves,
    // in its own attempt, which says why.
    let _ = move_all(&core.shared).await;
}

/// Moves the login of every job whose stored link holds one. It stops at
/// the first the credential store does not answer for: each of the others
/// is moved by its next attempt, or tried again at the next open.
async fn move_all(shared: &Shared) -> Result<(), AppError> {
    let jobs = shared.jobs.state.jobs(None).await?;
    for job in jobs.into_iter().filter(|job| job.input.has_login()) {
        if let Err(error) = move_one(shared, job.id).await {
            return match error {
                AppError::Credentials(_) => Ok(()),
                other => Err(other),
            };
        }
    }
    Ok(())
}

/// The job, its stored link's login moved into its sealed context first.
pub(crate) async fn move_one(shared: &Shared, id: JobId) -> Result<JobRecord, AppError> {
    let _editing = shared.contexts.editing.lock().await;
    let job = shared.jobs.get(id).await?;
    if !job.input.has_login() {
        return Ok(job);
    }
    let login = request_rules::take_login(job.input.clone())
        .ok()
        .and_then(|(_, login)| login);
    let mut context = stored_context(shared, &job).await?;
    adopt(&mut context, login);
    let revision = job
        .context_revision
        .checked_add(1)
        .ok_or_else(|| AppError::InvalidInput("the job's request options cannot change again".to_owned()))?;
    let write = if context == RequestContext::default() {
        StateWrite::DeleteRequestContext(id)
    } else {
        let sealed = shared.contexts.seal(id, revision, &context).await?;
        StateWrite::PutRequestContext { job: id, sealed }
    };
    let bare = job.input.without_login();
    let change = |job: &mut JobRecord| {
        job.input = bare;
        job.context_revision = revision;
    };
    shared.jobs.update(id, change, vec![write]).await?;
    // The link with its login stays in the store's files until they are
    // overwritten, as a forgotten job's does.
    shared.jobs.state.purge().await?;
    shared.jobs.events.publish(DomainEvent::JobUpdated { job: id });
    shared.jobs.get(id).await
}

/// Whether the job has credentials: its own, sealed, or a login its
/// stored link still holds.
pub(crate) async fn holds_credentials(shared: &Shared, job: &JobRecord) -> Result<bool, AppError> {
    if job.input.has_login() {
        return Ok(true);
    }
    Ok(stored_context(shared, job).await?.credentials.is_some())
}

async fn stored_context(shared: &Shared, job: &JobRecord) -> Result<RequestContext, AppError> {
    match shared.jobs.state.request_context(job.id).await? {
        Some(sealed) => shared
            .contexts
            .open(job.id, job.context_revision, &sealed)
            .await
            .map_err(AppError::Credentials),
        None => Ok(RequestContext::default()),
    }
}
