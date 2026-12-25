use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use async_trait::async_trait;
use bw_core::ports::{CredentialError, CredentialPort};
use bw_core::request::{CredentialRef, Secret};
use tokio::sync::watch;

/// A keychain in memory. It can be made unavailable, as a locked or
/// missing keychain is, unreadable, as one holding a damaged entry is,
/// emptied, as a reset one is, and held, as one waiting on a system prompt
/// is.
#[derive(Debug, Default)]
pub struct MemoryCredentials {
    secrets: Mutex<HashMap<String, Secret>>,
    is_unavailable: AtomicBool,
    is_unreadable: AtomicBool,
    is_held: watch::Sender<bool>,
    are_creates_held: watch::Sender<bool>,
    are_deletes_refused: AtomicBool,
}

impl MemoryCredentials {
    /// Makes every later fetch wait until released, or releases them.
    pub fn set_held(&self, is_held: bool) {
        self.is_held.send_replace(is_held);
    }

    /// Makes every later create wait until released, or releases them. A
    /// create dropped while it waits stores nothing.
    pub fn set_creates_held(&self, are_held: bool) {
        self.are_creates_held.send_replace(are_held);
    }

    /// Makes every later delete fail, as a keychain that refuses to remove
    /// an entry does, or work again.
    pub fn set_deletes_refused(&self, are_refused: bool) {
        self.are_deletes_refused.store(are_refused, Ordering::SeqCst);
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
        let mut is_held = self.is_held.subscribe();
        let _ = is_held.wait_for(|is_held| !is_held).await;
        self.check(reference)?;
        if self.is_unreadable.load(Ordering::SeqCst) {
            return Err(CredentialError::unreadable(reference, "two entries match"));
        }
        Ok(self.lock().get(&reference.0).cloned())
    }

    async fn create(&self, reference: &CredentialRef, secret: &Secret) -> Result<(), CredentialError> {
        let mut are_held = self.are_creates_held.subscribe();
        let _ = are_held.wait_for(|are_held| !are_held).await;
        self.check(reference)?;
        match self.lock().entry(reference.0.clone()) {
            Entry::Occupied(_) => Err(CredentialError::exists(reference)),
            Entry::Vacant(vacant) => {
                vacant.insert(secret.clone());
                Ok(())
            }
        }
    }

    async fn delete(&self, reference: &CredentialRef) -> Result<(), CredentialError> {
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
