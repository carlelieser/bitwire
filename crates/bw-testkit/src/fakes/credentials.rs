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

/// A keychain in memory. It can be made unavailable, as a locked or
/// missing keychain is, unreadable, as one holding a damaged entry is,
/// emptied, as a reset one is, and held, as one waiting on a system prompt
/// is. It counts the calls made to it.
#[derive(Debug, Default)]
pub struct MemoryCredentials {
    secrets: Mutex<HashMap<String, Secret>>,
    is_unavailable: AtomicBool,
    is_unreadable: AtomicBool,
    is_held: watch::Sender<bool>,
    calls: AtomicUsize,
}

impl MemoryCredentials {
    /// Makes every later call wait until released, or releases them.
    pub fn set_held(&self, is_held: bool) {
        self.is_held.send_replace(is_held);
    }

    /// How many calls reached the keychain, of any kind.
    pub fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }

    /// Counts a call, then waits while the keychain is held.
    async fn reach(&self) {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let mut is_held = self.is_held.subscribe();
        let _ = is_held.wait_for(|is_held| !is_held).await;
    }

    /// Makes every later call fail, or work again.
    pub fn set_unavailable(&self, is_unavailable: bool) {
        self.is_unavailable.store(is_unavailable, Ordering::SeqCst);
    }

    /// Makes every later fetch fail as an entry the keychain cannot hand
    /// back does, or work again.
    pub fn set_unreadable(&self, is_unreadable: bool) {
        self.is_unreadable.store(is_unreadable, Ordering::SeqCst);
    }

    /// Drops every stored secret.
    pub fn clear(&self) {
        self.lock().clear();
    }

    /// The secret stored under `reference`, as the test sees it.
    pub fn secret(&self, reference: &str) -> Option<Secret> {
        self.lock().get(reference).cloned()
    }

    /// The names of every stored secret, in order.
    pub fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = self.lock().keys().cloned().collect();
        names.sort();
        names
    }

    /// Stores `secret` under `reference` as a keychain the user changed would.
    pub fn put(&self, reference: &str, secret: &str) {
        self.lock().insert(reference.to_owned(), Secret::new(secret));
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
        self.reach().await;
        self.check(reference)?;
        if self.is_unreadable.load(Ordering::SeqCst) {
            return Err(CredentialError::unreadable(reference, "two entries match"));
        }
        Ok(self.lock().get(&reference.0).cloned())
    }

    async fn create(&self, reference: &CredentialRef, secret: &Secret) -> Result<(), CredentialError> {
        self.reach().await;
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
        self.reach().await;
        self.check(reference)?;
        self.lock().insert(reference.0.clone(), secret.clone());
        Ok(())
    }

    async fn delete(&self, reference: &CredentialRef) -> Result<(), CredentialError> {
        self.reach().await;
        self.check(reference)?;
        self.lock().remove(&reference.0);
        Ok(())
    }
}
