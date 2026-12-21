//! `CredentialPort` on the OS keychain: Keychain Services on macOS, the
//! Credential Manager on Windows, the Secret Service elsewhere (NFR-S2).
//! The store opens on first use, so an engine that never stores a secret
//! never reaches the keychain.

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use bw_core::ports::{CredentialError, CredentialPort};
use bw_core::request::{CredentialRef, Secret};
use keyring_core::{CredentialStore, Entry, Error};

/// Opens a credential store.
pub type OpenStore = fn() -> keyring_core::Result<Arc<CredentialStore>>;

/// Secrets under one service name, each by its reference.
pub struct Keychain {
    service: String,
    open: OpenStore,
    store: Mutex<Option<Arc<CredentialStore>>>,
}

impl Keychain {
    /// The system's keychain.
    pub fn native(service: impl Into<String>) -> Self {
        Self::on(service, native_store)
    }

    /// The store `open` gives, opened on first use.
    pub fn on(service: impl Into<String>, open: OpenStore) -> Self {
        Self {
            service: service.into(),
            open,
            store: Mutex::new(None),
        }
    }

    fn entry(&self, reference: &CredentialRef) -> Result<Entry, CredentialError> {
        let failed = |error: Error| CredentialError::new(reference, error.to_string());
        let mut store = self.store.lock().expect("keychain lock");
        let opened = match store.as_ref() {
            Some(opened) => Arc::clone(opened),
            None => Arc::clone(store.insert((self.open)().map_err(failed)?)),
        };
        Entry::new_in_store(&opened, &self.service, &reference.0).map_err(failed)
    }
}

#[async_trait]
impl CredentialPort for Keychain {
    async fn fetch(&self, reference: &CredentialRef) -> Result<Option<Secret>, CredentialError> {
        let entry = self.entry(reference)?;
        let read = blocking(reference, move || entry.get_password()).await;
        match read {
            Ok(Ok(password)) => Ok(Some(Secret::new(password))),
            Ok(Err(Error::NoEntry)) => Ok(None),
            Ok(Err(error)) => Err(CredentialError::new(reference, error.to_string())),
            Err(error) => Err(error),
        }
    }

    async fn store(&self, reference: &CredentialRef, secret: &Secret) -> Result<(), CredentialError> {
        let entry = self.entry(reference)?;
        let secret = secret.clone();
        blocking(reference, move || entry.set_password(secret.expose()))
            .await?
            .map_err(|error| CredentialError::new(reference, error.to_string()))
    }
}

/// Runs a keychain call off the async workers: it may wait on the system.
async fn blocking<T: Send + 'static>(
    reference: &CredentialRef,
    call: impl FnOnce() -> T + Send + 'static,
) -> Result<T, CredentialError> {
    tokio::task::spawn_blocking(call)
        .await
        .map_err(|error| CredentialError::new(reference, format!("the keychain call stopped: {error}")))
}

#[cfg(target_os = "macos")]
fn native_store() -> keyring_core::Result<Arc<CredentialStore>> {
    Ok(apple_native_keyring_store::keychain::Store::new()?)
}

#[cfg(target_os = "windows")]
fn native_store() -> keyring_core::Result<Arc<CredentialStore>> {
    Ok(windows_native_keyring_store::Store::new()?)
}

#[cfg(all(unix, not(target_os = "macos")))]
fn native_store() -> keyring_core::Result<Arc<CredentialStore>> {
    Ok(zbus_secret_service_keyring_store::Store::new()?)
}
