//! The manual proxy's password (A-105): kept by `CredentialPort` under
//! `proxy.manual:<instance id>`, never in the store, a view, an event, or a
//! log line. A stored mark says whether the store may hold it and for
//! which proxy, so an engine that never saved one never calls the store,
//! and `passwordSaved` comes from the mark, never from a read of the
//! secret. A change of the proxy's kind, host, port or user, by any
//! layer, stops trusting it and deletes it; each store call is bounded
//! and runs outside the settings lock.

mod flows;
mod mark;
mod start;
#[cfg(test)]
mod tests;

use std::sync::{Arc, Mutex, MutexGuard};

use bw_core::instance::InstanceId;
use bw_core::job::JobErrorKind;
use bw_core::ports::{
    AdapterFailure, CredentialError, CredentialErrorKind, CredentialPort, FailureDetail, Retry,
};
use bw_core::proxy::PasswordRemoved;
use bw_core::request::{CredentialRef, Secret};

pub(in crate::settings) use self::mark::Mark;
use self::mark::{Cause, MARK_KEY};
pub(crate) use self::start::settle_at_start;
use crate::jobs::Jobs;
use crate::{AppError, ProxyKeys};

/// The start of the password's name in the credential store; the
/// instance id follows.
const REFERENCE: &str = "proxy.manual";

/// What the settings view shows of the password.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct PasswordFacts {
    pub is_saved: bool,
    pub removed: Option<PasswordRemoved>,
}

/// The password in the credential store, and the mark that says what it
/// holds.
#[derive(Clone)]
pub(crate) struct ProxyPassword(Arc<Held>);

struct Held {
    credentials: Arc<dyn CredentialPort>,
    reference: CredentialRef,
    /// One store call at a time; never taken while the settings lock is.
    calls: tokio::sync::Mutex<()>,
    /// The stored mark, as last committed.
    mark: Mutex<Mark>,
}

impl ProxyPassword {
    /// The password of instance `instance`, its mark read from `jobs`'
    /// store. No store call.
    pub async fn load(
        jobs: &Jobs,
        credentials: Arc<dyn CredentialPort>,
        instance: InstanceId,
    ) -> Result<Self, AppError> {
        let text = jobs.state.setting(MARK_KEY).await?;
        Ok(Self(Arc::new(Held {
            credentials,
            reference: CredentialRef(format!("{REFERENCE}:{instance}")),
            calls: tokio::sync::Mutex::default(),
            mark: Mutex::new(Mark::read(text.as_deref())),
        })))
    }

    pub fn facts(&self, proxy: &ProxyKeys) -> PasswordFacts {
        let mark = self.mark();
        PasswordFacts {
            is_saved: mark.is_saved_for(proxy),
            removed: mark.password_removed.map(PasswordRemoved::from),
        }
    }

    /// The password to send to `proxy`: only one saved for that very
    /// proxy, read from the store at this need. Any other, and one whose
    /// delete is owed, is never read and fails as a sign-in still needed.
    pub async fn to_send(&self, proxy: &ProxyKeys) -> Result<Secret, AdapterFailure> {
        if !self.mark().is_saved_for(proxy) {
            return Err(sign_in_needed());
        }
        let fetched = self.0.credentials.fetch(&self.0.reference).await;
        let password = fetched.map_err(|error| store_failure(&error, "read"))?;
        password.ok_or_else(sign_in_needed)
    }

    /// The mark a write that puts `proxy` in effect leaves, when it is not
    /// the one stored: it goes in that write's commit.
    pub(in crate::settings) fn after_write(&self, proxy: &ProxyKeys) -> Option<Mark> {
        let current = self.mark().clone();
        let next = current.after(proxy, Cause::Write);
        (next != current).then_some(next)
    }

    /// Keeps `mark`, just committed, as the one stored.
    pub(in crate::settings) fn keep(&self, mark: Mark) {
        *self.mark() = mark;
    }

    fn mark(&self) -> MutexGuard<'_, Mark> {
        self.0.mark.lock().expect("password mark lock")
    }
}

fn sign_in_needed() -> AdapterFailure {
    let message = "the proxy asks for a sign-in and no password is saved for it";
    AdapterFailure::new(JobErrorKind::AuthRequired, Retry::Fatal, message)
        .with_detail(FailureDetail::ProxySignInNeeded)
}

/// The failure of a store call, `verb` naming it: `save`, `delete` or
/// `read`. It names the store's kind of failure, never the password.
fn store_failure(error: &CredentialError, verb: &str) -> AdapterFailure {
    let detail = match error.kind {
        CredentialErrorKind::Unreadable => FailureDetail::CredentialsUnreadable,
        CredentialErrorKind::Unavailable | CredentialErrorKind::Exists => {
            FailureDetail::CredentialsUnavailable
        }
    };
    let message = format!(
        "the credential store could not {verb} the proxy password: {}",
        error.message
    );
    AdapterFailure::new(JobErrorKind::Storage, Retry::Fatal, message).with_detail(detail)
}
