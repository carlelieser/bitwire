use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use async_trait::async_trait;
use bw_core::instance::InstanceId;
use bw_core::ports::{CredentialError, CredentialPort};
use bw_core::request::{CredentialRef, Secret};
use tokio::sync::watch;

/// The instance id a test's engine runs as, so its secrets' names are known.
pub const TEST_INSTANCE: InstanceId = InstanceId::from_bytes([7; 16]);

/// A keychain in memory that can be made unavailable, unreadable, emptied,
/// or held, as a real one can be.
#[derive(Debug, Default)]
pub struct MemoryCredentials {
    secrets: Mutex<HashMap<String, Secret>>,
    is_unavailable: AtomicBool,
    is_unreadable: AtomicBool,
    is_held: watch::Sender<bool>,
    are_creates_held: watch::Sender<bool>,
    are_changes_held: watch::Sender<bool>,
    are_deletes_refused: AtomicBool,
    calls: AtomicUsize,
}

impl MemoryCredentials {
    /// Holds fetches only.
    pub fn set_held(&self, is_held: bool) {
        self.is_held.send_replace(is_held);
    }

    /// A create dropped while it waits stores nothing.
    pub fn set_creates_held(&self, are_held: bool) {
        self.are_creates_held.send_replace(are_held);
    }

    /// One dropped while it waits changes nothing.
    pub fn set_changes_held(&self, are_held: bool) {
        self.are_changes_held.send_replace(are_held);
    }

    pub fn set_deletes_refused(&self, are_refused: bool) {
        self.are_deletes_refused.store(are_refused, Ordering::SeqCst);
    }

    pub fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }

    pub fn set_unavailable(&self, is_unavailable: bool) {
        self.is_unavailable.store(is_unavailable, Ordering::SeqCst);
    }

    pub fn set_unreadable(&self, is_unreadable: bool) {
        self.is_unreadable.store(is_unreadable, Ordering::SeqCst);
    }

    pub fn clear(&self) {
        self.lock().clear();
    }

    pub fn secret(&self, reference: &str) -> Option<Secret> {
        self.lock().get(reference).cloned()
    }

    pub fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = self.lock().keys().cloned().collect();
        names.sort();
        names
    }

    pub fn put(&self, reference: &str, secret: &str) {
        self.lock().insert(reference.to_owned(), Secret::new(secret));
    }

    async fn reach(&self, hold: &watch::Sender<bool>) {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let mut is_held = hold.subscribe();
        let _ = is_held.wait_for(|is_held| !is_held).await;
    }

    fn check(&self, reference: &CredentialRef) -> Result<(), CredentialError> {
        if self.is_unavailable.load(Ordering::SeqCst) {
            return Err(CredentialError::new(reference, "the keychain is locked"));
        }
        Ok(())
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, Secret>> {
        self.secrets.lock().expect("credentials lock")
    }
}

#[async_trait]
impl CredentialPort for MemoryCredentials {
    async fn fetch(&self, reference: &CredentialRef) -> Result<Option<Secret>, CredentialError> {
        self.reach(&self.is_held).await;
        self.check(reference)?;
        if self.is_unreadable.load(Ordering::SeqCst) {
            return Err(CredentialError::unreadable(reference, "two entries match"));
        }
        Ok(self.lock().get(&reference.0).cloned())
    }

    async fn create(&self, reference: &CredentialRef, secret: &Secret) -> Result<(), CredentialError> {
        self.reach(&self.are_creates_held).await;
        self.check(reference)?;
        match self.lock().entry(reference.0.clone()) {
            Entry::Occupied(_) => Err(CredentialError::exists(reference)),
            Entry::Vacant(vacant) => {
                vacant.insert(secret.clone());
                Ok(())
            }
        }
    }

    async fn replace(&self, reference: &CredentialRef, secret: &Secret) -> Result<(), CredentialError> {
        self.reach(&self.are_changes_held).await;
        self.check(reference)?;
        self.lock().insert(reference.0.clone(), secret.clone());
        Ok(())
    }

    async fn delete(&self, reference: &CredentialRef) -> Result<(), CredentialError> {
        self.reach(&self.are_changes_held).await;
        self.check(reference)?;
        if self.are_deletes_refused.load(Ordering::SeqCst) {
            return Err(CredentialError::new(
                reference,
                "the keychain refused the removal",
            ));
        }
        self.lock().remove(&reference.0);
        Ok(())
    }
}
