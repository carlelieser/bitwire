use std::fmt;

use async_trait::async_trait;

use crate::request::{CredentialRef, Secret};

/// Secrets kept outside the database: the OS keychain, or the file vault
/// on headless installs (ARCHITECTURE §6, §12.3).
#[async_trait]
pub trait CredentialPort: Send + Sync {
    /// The secret stored under `reference`; `None` when there is none.
    async fn fetch(&self, reference: &CredentialRef) -> Result<Option<Secret>, CredentialError>;

    /// Stores `secret` under `reference`, replacing any there.
    async fn store(&self, reference: &CredentialRef, secret: &Secret) -> Result<(), CredentialError>;
}

/// The credential store could not be reached or refused the call. It never
/// carries the secret.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CredentialError {
    pub reference: CredentialRef,
    pub message: String,
}

impl CredentialError {
    pub fn new(reference: &CredentialRef, message: impl Into<String>) -> Self {
        Self {
            reference: reference.clone(),
            message: message.into(),
        }
    }
}

impl fmt::Display for CredentialError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "the credential store failed for {}: {}",
            self.reference.0, self.message
        )
    }
}

impl std::error::Error for CredentialError {}
