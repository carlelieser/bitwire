//! What a moved link login owes the store's files (A-164). A move's commit
//! marks the scrub owed; the write-ahead log is then emptied, tried again
//! after each of [`RETRIES`], the files purged and the backups scrubbed,
//! and only then is the mark cleared. While it is owed the scrub is tried
//! again at each checkpoint interval, at a clean exit and at the next
//! start; the engine goes on meanwhile, as the login is no more exposed
//! than it was before the move.

use std::sync::atomic::AtomicUsize;
use std::sync::{Arc, Weak};
use std::time::Duration;

use bw_core::ports::StateWrite;
use tokio::sync::watch;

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

/// What this engine knows of the logins stored links held.
pub(crate) struct Logins {
    /// Set while the store's files may still hold a moved login's old copy.
    pub owed: watch::Sender<bool>,
    /// How many stored links still held a login when this start's pass ended.
    pub not_moved: AtomicUsize,
}

impl Logins {
    pub fn new() -> Self {
        Self {
            owed: watch::Sender::new(false),
            not_moved: AtomicUsize::new(0),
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
async fn settle(jobs: &Jobs) -> Result<(), AppError> {
    flushed(jobs).await?;
    jobs.state.purge().await?;
    jobs.state.scrub_backups().await?;
    let cleared = StateWrite::DeleteSetting(OWED_MARK.to_owned());
    jobs.state.commit(vec![cleared]).await?;
    Ok(())
}

/// The log emptied, tried again after each of [`RETRIES`].
async fn flushed(jobs: &Jobs) -> Result<(), AppError> {
    let mut flushed = jobs.state.checkpoint().await;
    for wait in RETRIES {
        if flushed.is_ok() {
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
    if settle(&shared.jobs).await.is_ok() {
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
pub(crate) async fn retry(shared: &Shared) {
    if *shared.logins.owed.borrow() {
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
        retry(&core.shared).await;
    }
}
