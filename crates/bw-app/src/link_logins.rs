//! A job added before a link's user name and password moved into its
//! credentials still holds them in its stored link. Each one moves into the
//! job's sealed context as `job.add` moves them, unless the job has
//! credentials of its own, and leaves the link, in one commit; the store's
//! files and the copies taken before migrations are then overwritten, so
//! the old link cannot be read back (A-164, [`scrub`]). The engine moves
//! every such job before its start returns, so no job is served while one
//! is pending, and gives the credential store [`DEADLINE`] in all to
//! answer; a job that pass leaves keeps its login in its link, moves it at
//! its next attempt before anything is sent, and is tried again at the
//! next start. Until then every view, event, and message shows the link
//! without it (`Locator`'s `Display` and `Debug`). A login no job could
//! send, such as a user name with a colon, leaves the link and is dropped.

use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use bw_core::ids::JobId;
use bw_core::ports::{DomainEvent, JobRecord, StateWrite};
use bw_core::request::{Credentials, RequestContext};
use bw_core::request_rules;
use tokio::sync::watch;

use crate::engine::Shared;
use crate::{AppError, Engine};

pub(crate) use self::scrub::Logins;
pub use self::warning::LoginWarning;

pub(crate) mod scrub;
mod warning;

/// How long the start waits on the credential store (A-105, A-164).
const DEADLINE: Duration = Duration::from_secs(10);

impl Engine {
    /// The warnings about stored links' logins that hold now, for the
    /// diagnostics report.
    pub fn login_warnings(&self) -> Vec<LoginWarning> {
        let logins = &self.core.shared.logins;
        let count = logins.not_moved.load(Ordering::SeqCst);
        let not_moved = (count > 0).then_some(LoginWarning::LinkLoginsNotMoved { count });
        let owed = (*logins.owed.borrow()).then_some(LoginWarning::CredentialsScrubOwed);
        not_moved.into_iter().chain(owed).collect()
    }

    /// Whether the old copy of a moved login may still be in the store's
    /// files, now and at each change.
    pub fn scrub_owed(&self) -> watch::Receiver<bool> {
        self.core.shared.logins.owed.subscribe()
    }
}

/// `login`, a link's own, as `context`'s credentials unless it has some.
pub(crate) fn adopt(context: &mut RequestContext, login: Option<Credentials>) {
    if context.credentials.is_none() {
        context.credentials = login;
    }
}

/// The start's pass: deletes a key an earlier run's create may have left,
/// moves every stored link's login, warns of those left, and settles any
/// scrub this pass or an earlier run owes. Its credential work shares
/// [`DEADLINE`].
pub(crate) async fn at_start(shared: &Shared) -> Result<(), AppError> {
    let ends = shared.jobs.clock.now() + DEADLINE;
    shared.contexts.settle_pending().await?;
    let left = move_all(shared, ends).await?;
    shared.logins.not_moved.store(left, Ordering::SeqCst);
    if left > 0 {
        let warning = LoginWarning::LinkLoginsNotMoved { count: left };
        drop(shared.jobs.warnings.send(warning.to_string()));
    }
    if scrub::is_marked(&shared.jobs).await {
        scrub::settle_or_owe(shared).await;
    }
    Ok(())
}

/// Moves the login of every job whose stored link holds one, until the
/// credential store fails, the deadline passes, or a move cannot be
/// stored; says how many links still hold one.
async fn move_all(shared: &Shared, ends: Instant) -> Result<usize, AppError> {
    let held = holding(shared).await?;
    if held.is_empty() {
        return Ok(0);
    }
    let clock = &shared.jobs.clock;
    for id in held {
        let left = ends.saturating_duration_since(clock.now());
        if !moved_within(shared, id, left).await {
            break;
        }
    }
    Ok(holding(shared).await?.len())
}

async fn holding(shared: &Shared) -> Result<Vec<JobId>, AppError> {
    let jobs = shared.jobs.state.jobs(None).await?;
    let held = jobs.into_iter().filter(|job| job.input.has_login());
    Ok(held.map(|job| job.id).collect())
}

/// Whether the job's login moved, its credential calls bounded by `left`.
/// A failure leaves the login in the link, counted by the start's warning.
async fn moved_within(shared: &Shared, id: JobId, left: Duration) -> bool {
    let _editing = shared.contexts.editing.lock().await;
    let Ok(job) = shared.jobs.get(id).await else {
        return false;
    };
    let sealed = tokio::select! {
        biased;
        sealed = sealed(shared, &job) => sealed,
        () = shared.jobs.clock.sleep(left) => return false,
    };
    let Ok(sealed) = sealed else {
        return false;
    };
    let is_moved = commit(shared, &job, sealed).await.is_ok();
    if is_moved {
        published(shared, id);
    }
    is_moved
}

/// The job, its stored link's login moved into its sealed context first.
pub(crate) async fn move_one(shared: &Shared, id: JobId) -> Result<JobRecord, AppError> {
    {
        let _editing = shared.contexts.editing.lock().await;
        let job = shared.jobs.get(id).await?;
        if !job.input.has_login() {
            return Ok(job);
        }
        let sealed = sealed(shared, &job).await?;
        commit(shared, &job, sealed).await?;
    }
    scrub::settle_or_owe(shared).await;
    published(shared, id);
    shared.jobs.get(id).await
}

/// A move ready to commit: the job's next context revision and the write
/// of its context.
struct Sealed {
    revision: u32,
    write: StateWrite,
}

async fn sealed(shared: &Shared, job: &JobRecord) -> Result<Sealed, AppError> {
    let login = request_rules::take_login(job.input.clone())
        .ok()
        .and_then(|(_, login)| login);
    let mut context = stored_context(shared, job).await?;
    adopt(&mut context, login);
    let revision = job
        .context_revision
        .checked_add(1)
        .ok_or_else(|| AppError::InvalidInput("the job's request options cannot change again".to_owned()))?;
    let write = if context.is_empty() {
        StateWrite::DeleteRequestContext(job.id)
    } else {
        let sealed = shared.contexts.seal(job, revision, &context).await?;
        StateWrite::PutRequestContext { job: job.id, sealed }
    };
    Ok(Sealed { revision, write })
}

/// The bare link, the context, and the scrub's owed mark, in one commit.
async fn commit(shared: &Shared, job: &JobRecord, sealed: Sealed) -> Result<(), AppError> {
    let bare = job.input.without_login();
    let change = |job: &mut JobRecord| {
        job.input = bare;
        job.context_revision = sealed.revision;
    };
    let writes = vec![
        sealed.write,
        StateWrite::DeleteLastResponse(job.id),
        scrub::owed_mark(),
    ];
    shared.jobs.update(job.id, change, writes).await.map(drop)
}

fn published(shared: &Shared, id: JobId) {
    shared.jobs.events.publish(DomainEvent::JobUpdated {
        job: id,
        has_moved: false,
    });
}

async fn stored_context(shared: &Shared, job: &JobRecord) -> Result<RequestContext, AppError> {
    match shared.jobs.state.request_context(job.id).await? {
        Some(sealed) => shared
            .contexts
            .open(job, &sealed)
            .await
            .map(|opened| opened.context)
            .map_err(AppError::Credentials),
        None => Ok(RequestContext::default()),
    }
}
