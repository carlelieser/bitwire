//! `CredentialPort` on the OS keychain. The store opens on first use, so an
//! engine that never stores a secret never reaches the keychain. Calls run one
//! at a time on a thread of their own and fetches of one reference share the
//! call in flight, so a hung keychain parks one thread and nothing piles up
//! behind it; a queued call whose callers have all gone never runs.

mod worker;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use bw_core::ports::{CredentialError, CredentialPort};
use bw_core::request::{CredentialRef, Secret};
use keyring_core::{CredentialStore, Entry, Error};
use tokio::sync::oneshot;

use self::worker::Worker;

#[cfg(test)]
mod abandoned;
#[cfg(test)]
mod counted;
#[cfg(test)]
mod failing;
#[cfg(test)]
mod gated;
#[cfg(test)]
mod tests;

type OpenStore = fn() -> keyring_core::Result<Arc<CredentialStore>>;

type Fetched = Result<Option<Secret>, CredentialError>;

type Waiting = Arc<Mutex<HashMap<String, Vec<oneshot::Sender<Fetched>>>>>;

pub struct Keychain {
    service: String,
    open: OpenStore,
    store: Arc<Mutex<Option<Arc<CredentialStore>>>>,
    worker: Worker,
    fetching: Waiting,
}

impl Keychain {
    pub fn native(service: impl Into<String>) -> Self {
        Self::on(service, native_store)
    }

    /// For an engine that must never reach the system's keychain, as a test's.
    pub fn in_memory(service: impl Into<String>) -> Self {
        Self::on(service, memory_store)
    }

    fn on(service: impl Into<String>, open: OpenStore) -> Self {
        Self {
            service: service.into(),
            open,
            store: Arc::default(),
            worker: Worker::default(),
            fetching: Arc::default(),
        }
    }

    fn on_entry<T>(
        &self,
        reference: &CredentialRef,
        call: impl FnOnce(Entry) -> keyring_core::Result<T> + Send + 'static,
    ) -> impl FnOnce() -> keyring_core::Result<T> + Send + 'static {
        let (store, open) = (Arc::clone(&self.store), self.open);
        let (service, name) = (self.service.clone(), reference.0.clone());
        move || {
            let opened = opened(&store, open)?;
            Entry::new_in_store(&opened, &service, &name).and_then(call)
        }
    }

    async fn on_worker<T: Send + 'static>(
        &self,
        reference: &CredentialRef,
        call: impl FnOnce(Entry) -> keyring_core::Result<T> + Send + 'static,
    ) -> Result<keyring_core::Result<T>, CredentialError> {
        let call = self.on_entry(reference, call);
        let (sender, done) = oneshot::channel();
        if !self.worker.queue(answering(sender, call)) {
            return Err(gone(reference));
        }
        done.await.map_err(|_| gone(reference))
    }

    fn start_fetch(&self, reference: &CredentialRef) {
        let fetch = self.on_entry(reference, |entry| entry.get_password());
        let (fetching, name) = (Arc::clone(&self.fetching), reference.clone());
        let call = move || {
            if is_abandoned(&fetching, &name) {
                return;
            }
            let fetched = match fetch() {
                Ok(password) => Ok(Some(Secret::new(password))),
                Err(Error::NoEntry) => Ok(None),
                Err(error) => Err(failure(&name, &error)),
            };
            hand_out(&fetching, &name, &fetched);
        };
        if !self.worker.queue(Box::new(call)) {
            hand_out(&self.fetching, reference, &Err(gone(reference)));
        }
    }
}

/// Drops the fetch once no caller waits, so the next caller starts a fresh one.
fn is_abandoned(fetching: &Waiting, reference: &CredentialRef) -> bool {
    let mut fetching = fetching.lock().expect("keychain lock");
    let is_abandoned = fetching
        .get(&reference.0)
        .is_none_or(|waiting| waiting.iter().all(oneshot::Sender::is_closed));
    if is_abandoned {
        fetching.remove(&reference.0);
    }
    is_abandoned
}

fn answering<T: Send + 'static>(
    sender: oneshot::Sender<T>,
    call: impl FnOnce() -> T + Send + 'static,
) -> Box<dyn FnOnce() + Send> {
    Box::new(move || {
        if !sender.is_closed() {
            let _ = sender.send(call());
        }
    })
}

fn hand_out(fetching: &Waiting, reference: &CredentialRef, fetched: &Fetched) {
    let waiting = fetching.lock().expect("keychain lock").remove(&reference.0);
    for waiter in waiting.into_iter().flatten() {
        let _ = waiter.send(fetched.clone());
    }
}

fn gone(reference: &CredentialRef) -> CredentialError {
    CredentialError::new(reference, "the keychain thread is gone")
}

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
        let (sender, fetched) = oneshot::channel();
        let is_first = {
            let mut fetching = self.fetching.lock().expect("keychain lock");
            let waiting = fetching.entry(reference.0.clone()).or_default();
            waiting.push(sender);
            waiting.len() == 1
        };
        if is_first {
            self.start_fetch(reference);
        }
        fetched.await.map_err(|_| gone(reference))?
    }

    /// Reads before it writes; one call runs at a time, so nothing else in
    /// the engine writes the entry between the two.
    async fn create(&self, reference: &CredentialRef, secret: &Secret) -> Result<(), CredentialError> {
        let secret = secret.clone();
        let created = self.on_worker(reference, move |entry| match entry.get_password() {
            Ok(_) => Ok(false),
            Err(Error::NoEntry) => entry.set_password(secret.expose()).map(|()| true),
            Err(error) => Err(error),
        });
        match created.await? {
            Ok(true) => Ok(()),
            Ok(false) => Err(CredentialError::exists(reference)),
            Err(error) => Err(failure(reference, &error)),
        }
    }

    async fn replace(&self, reference: &CredentialRef, secret: &Secret) -> Result<(), CredentialError> {
        let secret = secret.clone();
        let replaced = self.on_worker(reference, move |entry| entry.set_password(secret.expose()));
        replaced.await?.map_err(|error| failure(reference, &error))
    }

    /// An entry that is not there is no failure.
    async fn delete(&self, reference: &CredentialRef) -> Result<(), CredentialError> {
        let deleted = self.on_worker(reference, |entry| match entry.delete_credential() {
            Ok(()) | Err(Error::NoEntry) => Ok(()),
            Err(error) => Err(error),
        });
        deleted.await?.map_err(|error| failure(reference, &error))
    }
}

/// `error` as the port reports it: what unlocking the store would not fix
/// is unreadable, the rest unavailable.
fn failure(reference: &CredentialRef, error: &Error) -> CredentialError {
    let message = error.to_string();
    match error {
        Error::Ambiguous(_)
        | Error::BadEncoding(_)
        | Error::BadDataFormat(..)
        | Error::BadStoreFormat(_)
        | Error::Invalid(..)
        | Error::TooLong(..) => CredentialError::unreadable(reference, message),
        _ => CredentialError::new(reference, message),
    }
}

fn memory_store() -> keyring_core::Result<Arc<CredentialStore>> {
    Ok(keyring_core::mock::Store::new()?)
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
