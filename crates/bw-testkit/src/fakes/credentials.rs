use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use async_trait::async_trait;
use bw_core::ports::{CredentialError, CredentialPort};
use bw_core::request::{CredentialRef, Secret};

/// A keychain in memory. It can be made unavailable, as a locked or
/// missing keychain is, and emptied, as a reset one is.
#[derive(Debug, Default)]
pub struct MemoryCredentials {
    secrets: Mutex<HashMap<String, Secret>>,
    is_unavailable: AtomicBool,
}

impl MemoryCredentials {
    /// Makes every later call fail, or work again.
    pub fn set_unavailable(&self, is_unavailable: bool) {
        self.is_unavailable.store(is_unavailable, Ordering::SeqCst);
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
        self.check(reference)?;
        Ok(self.lock().get(&reference.0).cloned())
    }

    async fn store(&self, reference: &CredentialRef, secret: &Secret) -> Result<(), CredentialError> {
        self.check(reference)?;
        self.lock().insert(reference.0.clone(), secret.clone());
        Ok(())
    }
}
