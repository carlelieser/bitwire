//! `CredentialPort` on the OS keychain: Keychain Services on macOS, the
//! Credential Manager on Windows, the Secret Service elsewhere (NFR-S2).
//! The store opens on first use, so an engine that never stores a secret
//! never reaches the keychain.

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use bw_core::ports::{CredentialError, CredentialPort};
use bw_core::request::{CredentialRef, Secret};
use keyring_core::{CredentialStore, Entry, Error};

#[cfg(test)]
mod tests;

/// Opens a credential store.
type OpenStore = fn() -> keyring_core::Result<Arc<CredentialStore>>;

/// Secrets under one service name, each by its reference.
pub struct Keychain {
    service: String,
    open: OpenStore,
    store: Arc<Mutex<Option<Arc<CredentialStore>>>>,
}

impl Keychain {
    /// The system's keychain.
    pub fn native(service: impl Into<String>) -> Self {
        Self::on(service, native_store)
    }

    /// The store `open` gives, opened on first use.
    fn on(service: impl Into<String>, open: OpenStore) -> Self {
        Self {
            service: service.into(),
            open,
            store: Arc::default(),
        }
    }

    /// Runs `call` on the entry for `reference`, off the async workers:
    /// opening the store and every keychain call may wait on the system.
    async fn with_entry<T: Send + 'static>(
        &self,
        reference: &CredentialRef,
        call: impl FnOnce(Entry) -> keyring_core::Result<T> + Send + 'static,
    ) -> Result<keyring_core::Result<T>, CredentialError> {
        let (store, open) = (Arc::clone(&self.store), self.open);
        let (service, name) = (self.service.clone(), reference.0.clone());
        let failed = |error: Error| CredentialError::new(reference, error.to_string());
        let run = move || {
            let opened = opened(&store, open)?;
            Ok(Entry::new_in_store(&opened, &service, &name).and_then(call))
        };
        let ran = tokio::task::spawn_blocking(run).await.map_err(|error| {
            CredentialError::new(reference, format!("the keychain call stopped: {error}"))
        })?;
        ran.map_err(failed)
    }
}

/// The store, opened on first use.
fn opened(
    store: &Mutex<Option<Arc<CredentialStore>>>,
    open: OpenStore,
) -> keyring_core::Result<Arc<CredentialStore>> {
    let mut store = store.lock().expect("keychain lock");
    match store.as_ref() {
        Some(opened) => Ok(Arc::clone(opened)),
        None => Ok(Arc::clone(store.insert(open()?))),
    }
}

#[async_trait]
impl CredentialPort for Keychain {
    async fn fetch(&self, reference: &CredentialRef) -> Result<Option<Secret>, CredentialError> {
        match self.with_entry(reference, |entry| entry.get_password()).await? {
            Ok(password) => Ok(Some(Secret::new(password))),
            Err(Error::NoEntry) => Ok(None),
            Err(error) => Err(CredentialError::new(reference, error.to_string())),
        }
    }

    /// Reads before it writes; one call runs at a time, so nothing else in
    /// the engine writes the entry between the two.
    async fn create(&self, reference: &CredentialRef, secret: &Secret) -> Result<(), CredentialError> {
        let secret = secret.clone();
        let create = move |entry: Entry| match entry.get_password() {
            Ok(_) => Ok(false),
            Err(Error::NoEntry) => entry.set_password(secret.expose()).map(|()| true),
            Err(error) => Err(error),
        };
        match self.with_entry(reference, create).await? {
            Ok(true) => Ok(()),
            Ok(false) => Err(CredentialError::exists(reference)),
            Err(error) => Err(CredentialError::new(reference, error.to_string())),
        }
    }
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
