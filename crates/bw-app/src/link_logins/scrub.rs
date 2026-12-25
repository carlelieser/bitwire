//! The store's files can keep a moved login's old copy until the
//! write-ahead log is emptied, the files purged and the backups scrubbed,
//! so the scrub stays owed until then. The engine goes on meanwhile, as the
//! login is no more exposed than it was before the move.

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

const OWED_MARK: &str = "credentials.scrub_owed";

const RETRIES: [Duration; 3] = [
    Duration::from_millis(100),
    Duration::from_millis(400),
    Duration::from_millis(1_600),
];

const QUIET: Duration = Duration::from_secs(1);
const SOON: Duration = Duration::from_secs(5);

pub(crate) struct Logins {
    pub owed: watch::Sender<bool>,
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

pub(crate) fn owed_mark() -> StateWrite {
    StateWrite::PutSetting {
        key: OWED_MARK.to_owned(),
        value: "1".to_owned(),
    }
}

/// A mark that cannot be read counts as held.
pub(crate) async fn is_marked(jobs: &Jobs) -> bool {
    !matches!(jobs.state.setting(OWED_MARK).await, Ok(None))
}

async fn settle(jobs: &Jobs, stopping: Option<&AtomicBool>) -> Result<(), AppError> {
    flushed(jobs, stopping).await?;
    jobs.state.purge().await?;
    jobs.state.scrub_backups().await?;
    let cleared = StateWrite::DeleteSetting(OWED_MARK.to_owned());
    jobs.write(vec![cleared]).await?;
    Ok(())
}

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

pub(crate) async fn settle_or_owe(shared: &Shared) {
    let _settling = shared.logins.settling.lock().await;
    settled_or_owed(shared, None).await;
}

/// The stop is read under the lock the exit's scrub holds for its whole
/// run, so none starts after it.
async fn settle_beside(core: &Core) {
    let shared = &core.shared;
    let _settling = shared.logins.settling.lock().await;
    if !core.is_stopping.load(Ordering::SeqCst) {
        settled_or_owed(shared, Some(&core.is_stopping)).await;
    }
}

async fn settled_or_owed(shared: &Shared, stopping: Option<&AtomicBool>) {
    if settle(&shared.jobs, stopping).await.is_ok() {
        shared.logins.owed.send_replace(false);
        return;
    }
    let was_owed = shared.logins.owed.send_replace(true);
    if !was_owed {
        let warning = LoginWarning::CredentialsScrubOwed.to_string();
        shared.jobs.warnings.send(warning);
    }
}

async fn retry(core: &Core) {
    if *core.shared.logins.owed.borrow() {
        settle_beside(core).await;
    }
}

/// Runs whenever the store holds the mark, even before the scrub that
/// follows a commit has run.
pub(crate) async fn at_exit(shared: &Shared) {
    if is_marked(&shared.jobs).await {
        settle_or_owe(shared).await;
    }
}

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

/// `asked` is subscribed before any commit it must see.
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
