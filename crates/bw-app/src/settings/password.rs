//! The manual proxy's password (A-105 A2): kept by `CredentialPort` under
//! `proxy.manual`, never in the store, a view, an event, or a log line.
//! Whether one is saved is learnt as the engine starts, kept in memory,
//! and changed by each write; a store that cannot be reached reads as none
//! saved. Unsetting `proxy.manual.user` deletes it, by any write, and so
//! does a start that finds the user gone.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Weak};

use bw_core::api::proxy::MAX_PROXY_PASSWORD_BYTES;
use bw_core::api::settings::SettingsView;
use bw_core::job::JobErrorKind;
use bw_core::ports::{
    AdapterFailure, CredentialError, CredentialErrorKind, CredentialPort, DomainEvent, FailureDetail, Retry,
};
use bw_core::request::{CredentialRef, Secret};

use super::{LiveSettings, SettingsReader, invalid};
use crate::engine::{Core, Shared};
use crate::{AppError, Settings};

/// Where the password is kept in the credential store.
const REFERENCE: &str = "proxy.manual";

/// The password in the credential store, and whether one is saved.
#[derive(Clone)]
pub(crate) struct ProxyPassword(Arc<Held>);

struct Held {
    credentials: Arc<dyn CredentialPort>,
    /// One store call at a time, with the read of the user it acts on.
    calls: tokio::sync::Mutex<()>,
    is_saved: AtomicBool,
}

impl ProxyPassword {
    pub fn new(credentials: Arc<dyn CredentialPort>) -> Self {
        Self(Arc::new(Held {
            credentials,
            calls: tokio::sync::Mutex::default(),
            is_saved: AtomicBool::new(false),
        }))
    }

    pub fn is_saved(&self) -> bool {
        self.0.is_saved.load(Ordering::SeqCst)
    }

    async fn store(&self, password: &Secret) -> Result<(), AppError> {
        let _call = self.0.calls.lock().await;
        let stored = self.0.credentials.replace(&reference(), password).await;
        stored.map_err(|error| store_failure(&error))?;
        self.0.is_saved.store(true, Ordering::SeqCst);
        Ok(())
    }

    async fn forget(&self) -> Result<(), AppError> {
        let _call = self.0.calls.lock().await;
        let deleted = self.0.credentials.delete(&reference()).await;
        deleted.map_err(|error| store_failure(&error))?;
        self.0.is_saved.store(false, Ordering::SeqCst);
        Ok(())
    }

    /// Whether a password is saved while `proxy.manual.user` is set, and
    /// deletes one while it is not; true when that changed what is shown.
    async fn learn(&self, settings: &SettingsReader) -> Result<bool, CredentialError> {
        let _call = self.0.calls.lock().await;
        let reference = reference();
        let is_saved = if settings.get().proxy.user.is_some() {
            self.0.credentials.fetch(&reference).await?.is_some()
        } else {
            self.0.credentials.delete(&reference).await?;
            false
        };
        let was_saved = self.0.is_saved.swap(is_saved, Ordering::SeqCst);
        Ok(was_saved != is_saved)
    }
}

fn reference() -> CredentialRef {
    CredentialRef(REFERENCE.to_owned())
}

/// The refusal of a write the store could not take; it names the store's
/// kind of failure, never the password.
fn store_failure(error: &CredentialError) -> AppError {
    let detail = match error.kind {
        CredentialErrorKind::Unreadable => FailureDetail::CredentialsUnreadable,
        CredentialErrorKind::Unavailable | CredentialErrorKind::Exists => {
            FailureDetail::CredentialsUnavailable
        }
    };
    let message = format!("the proxy password could not be written: {}", error.message);
    let failure = AdapterFailure::new(JobErrorKind::Storage, Retry::Fatal, message).with_detail(detail);
    AppError::Credentials(failure)
}

/// A password that is none or longer than its bound, refused without its text.
fn check_length(password: &Secret) -> Result<(), AppError> {
    let bytes = password.expose().len();
    if bytes == 0 {
        return Err(invalid("password", "is empty"));
    }
    if bytes > MAX_PROXY_PASSWORD_BYTES {
        let reason = format!("may hold at most {MAX_PROXY_PASSWORD_BYTES} bytes");
        return Err(invalid("password", &reason));
    }
    Ok(())
}

impl LiveSettings {
    /// `proxy.setPassword`: keeps `password` in place of any saved, while
    /// `proxy.manual.user` is set; under the settings lock, so no change of
    /// the user comes between.
    pub async fn save_password(&self, shared: &Shared, password: &Secret) -> Result<SettingsView, AppError> {
        check_length(password)?;
        let _stored = self.stored.lock().await;
        if self.get().proxy.user.is_none() {
            return Err(invalid("proxy.manual.user", "is not set"));
        }
        shared.proxy_password.store(password).await?;
        shared.jobs.events.publish(DomainEvent::SettingsChanged);
        Ok(self.view(shared.proxy_password.is_saved()))
    }

    /// `proxy.clearPassword`: deletes the saved password, if there is one.
    pub async fn clear_password(&self, shared: &Shared) -> Result<SettingsView, AppError> {
        let _stored = self.stored.lock().await;
        shared.proxy_password.forget().await?;
        shared.jobs.events.publish(DomainEvent::SettingsChanged);
        Ok(self.view(shared.proxy_password.is_saved()))
    }

    /// Deletes the password when `next` unsets the user in effect now,
    /// before `next` is stored; a store that refuses refuses the change.
    pub(super) async fn forget_password_if_unset(
        &self,
        shared: &Shared,
        next: &Settings,
    ) -> Result<(), AppError> {
        let is_unset = self.get().proxy.user.is_some() && next.proxy.user.is_none();
        if is_unset {
            shared.proxy_password.forget().await?;
        }
        Ok(())
    }
}

/// Learns at start whether a password is saved, deleting it if the user is
/// gone, without holding the engine: a store that hangs holds this alone.
pub(crate) async fn learn_at_start(core: Weak<Core>) {
    let Some(core) = core.upgrade() else {
        return;
    };
    let password = core.shared.proxy_password.clone();
    let settings = core.shared.settings.reader();
    let jobs = Arc::clone(&core.shared.jobs);
    drop(core);
    match password.learn(&settings).await {
        Ok(true) => jobs.events.publish(DomainEvent::SettingsChanged),
        Ok(false) => {}
        Err(_) => {
            let line = "the proxy password could not be checked in the credential store";
            drop(jobs.warnings.send(line.to_owned()));
        }
    }
}
