//! What a moved link login or an erased request context owes the store's
//! files (A-164, #607). A move's commit, or the store's commit that erases
//! a sealed context, marks the scrub owed; the write-ahead log is then
//! emptied, tried again after each of [`RETRIES`], the files purged and
//! the backups scrubbed, and only then does the scrub clear the mark, in a
//! commit of its own. The store never clears it. After a commit that
//! marked it, the scrub runs once the store is quiet ([`soon`]). While it
//! is owed the scrub is tried again at each checkpoint interval and at the
//! next start; the engine goes on meanwhile, as the login is no more
//! exposed than it was before the move. A clean exit runs it whenever the
//! mark is set ([`at_exit`]); once the engine begins to stop, no other
//! scrub starts, and one under way ends its attempt and waits for no
//! retry (#676).

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Weak};
use std::time::Duration;

use bw_core::ports::{ClockPort, StateWrite};
use tokio::sync::watch;
use tokio::sync::watch::error::RecvError;

use super::LoginWarning;
use crate::AppError;
use crate::engine::{Core, Shared};
use crate::jobs::Jobs;

/// The store's mark of a scrub owed: an engine mark (ARCHITECTURE §8.1).
const OWED_MARK: &str = "credentials.scrub_owed";

/// The waits before each retry of a checkpoint that failed.
const RETRIES: [Duration; 3] = [
    Duration::from_millis(100),
    Duration::from_millis(400),
    Duration::from_millis(1_600),
];

/// How long the store goes with no commit that marks the scrub owed
/// before the scrub runs.
const QUIET: Duration = Duration::from_secs(1);
/// The longest the scrub waits for that after the first such commit.
const SOON: Duration = Duration::from_secs(5);

/// What this engine knows of the logins stored links held.
pub(crate) struct Logins {
    /// Set while the store's files may still hold a moved login's old copy.
    pub owed: watch::Sender<bool>,
    /// How many stored links still held a login when this start's pass ended.
    pub not_moved: AtomicUsize,
    /// Held while a scrub runs, so two never overlap.
    settling: tokio::sync::Mutex<()>,
}

impl Logins {
    pub fn new() -> Self {
        Self {
            owed: watch::Sender::new(false),
            not_moved: AtomicUsize::new(0),
            settling: tokio::sync::Mutex::new(()),
        }
    }
}

/// The write that marks the scrub owed, in the move's own commit.
pub(crate) fn owed_mark() -> StateWrite {
    StateWrite::PutSetting {
        key: OWED_MARK.to_owned(),
        value: "1".to_owned(),
    }
}

/// Whether the store holds the mark; one that cannot be read counts as held.
pub(crate) async fn is_marked(jobs: &Jobs) -> bool {
    !matches!(jobs.state.setting(OWED_MARK).await, Ok(None))
}

/// Empties the log, purges, scrubs the backups, then clears the mark.
/// Once `stopping` is set, no further retry is waited for.
async fn settle(jobs: &Jobs, stopping: Option<&AtomicBool>) -> Result<(), AppError> {
    flushed(jobs, stopping).await?;
    jobs.state.purge().await?;
    jobs.state.scrub_backups().await?;
    let cleared = StateWrite::DeleteSetting(OWED_MARK.to_owned());
    jobs.write(vec![cleared]).await?;
    Ok(())
}

/// The log emptied, tried again after each of [`RETRIES`] until
/// `stopping` is set.
async fn flushed(jobs: &Jobs, stopping: Option<&AtomicBool>) -> Result<(), AppError> {
    let is_stopping = || stopping.is_some_and(|stopping| stopping.load(Ordering::SeqCst));
    let mut flushed = jobs.state.checkpoint().await;
    for wait in RETRIES {
        if flushed.is_ok() || is_stopping() {
            break;
        }
        jobs.clock.sleep(wait).await;
        flushed = jobs.state.checkpoint().await;
    }
    flushed.map_err(AppError::from)
}

/// Settles what a move left; when that fails, the scrub becomes owed, with
/// its warning written once.
pub(crate) async fn settle_or_owe(shared: &Shared) {
    let _settling = shared.logins.settling.lock().await;
    settled_or_owed(shared, None).await;
}

/// As [`settle_or_owe`], for a scrub beside the engine's calls, which runs
/// only while the engine is not stopping. The stop is read under the lock
/// the exit's scrub holds for its whole run, so none starts after it; one
/// begun before it ends the attempt under way, waits for no retry, and
/// stays owed, so the exit's retries are the only ones after the stop.
async fn settle_beside(core: &Core) {
    let shared = &core.shared;
    let _settling = shared.logins.settling.lock().await;
    if !core.is_stopping.load(Ordering::SeqCst) {
        settled_or_owed(shared, Some(&core.is_stopping)).await;
    }
}

/// Settles, or owes the scrub, with the lock held.
async fn settled_or_owed(shared: &Shared, stopping: Option<&AtomicBool>) {
    if settle(&shared.jobs, stopping).await.is_ok() {
        shared.logins.owed.send_replace(false);
        return;
    }
    let was_owed = shared.logins.owed.send_replace(true);
    if !was_owed {
        let warning = LoginWarning::CredentialsScrubOwed.to_string();
        drop(shared.jobs.warnings.send(warning));
    }
}

/// Tries an owed scrub again; one that fails again stays owed.
async fn retry(core: &Core) {
    if *core.shared.logins.owed.borrow() {
        settle_beside(core).await;
    }
}

/// Runs the scrub a clean exit owes: whenever the store holds the mark,
/// whether or not a scrub has failed yet, and before the one that follows
/// a commit has run (#622).
pub(crate) async fn at_exit(shared: &Shared) {
    if is_marked(&shared.jobs).await {
        settle_or_owe(shared).await;
    }
}

/// Tries an owed scrub again at each checkpoint interval, idle or not,
/// until the engine is gone.
pub(crate) async fn run(core: Weak<Core>, interval: Duration) {
    let Some((clock, mut owed)) = core.upgrade().map(|core| {
        let shared = &core.shared;
        (Arc::clone(&shared.jobs.clock), shared.logins.owed.subscribe())
    }) else {
        return;
    };
    loop {
        if owed.wait_for(|is_owed| *is_owed).await.is_err() {
            return;
        }
        clock.sleep(interval.max(Duration::from_millis(1))).await;
        let Some(core) = core.upgrade() else {
            return;
        };
        retry(&core).await;
    }
}

/// Runs the scrub, off the request path, soon after each commit that
/// marked it owed: once the store has gone [`QUIET`] with no other such
/// commit, and no later than [`SOON`] after the first. It warns only when
/// it fails. `asked` is the engine's `scrub_asked`, subscribed before any
/// commit it must see. Runs until the engine is gone.
pub(crate) async fn soon(core: Weak<Core>, mut asked: watch::Receiver<()>) {
    let Some(clock) = core.upgrade().map(|core| Arc::clone(&core.shared.jobs.clock)) else {
        return;
    };
    while asked.changed().await.is_ok() {
        if quieted(&*clock, &mut asked).await.is_err() {
            return;
        }
        let Some(core) = core.upgrade() else {
            return;
        };
        if is_marked(&core.shared.jobs).await {
            settle_beside(&core).await;
        }
    }
}

/// Waits until no commit has asked for the scrub for [`QUIET`], or until
/// [`SOON`] has passed; fails once the engine is gone.
async fn quieted(clock: &dyn ClockPort, asked: &mut watch::Receiver<()>) -> Result<(), RecvError> {
    let ends = clock.now() + SOON;
    loop {
        let left = ends.saturating_duration_since(clock.now());
        tokio::select! {
            biased;
            () = clock.sleep(QUIET.min(left)) => return Ok(()),
            changed = asked.changed() => changed?,
        }
    }
}
