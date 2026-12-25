use std::fmt;

use async_trait::async_trait;

use crate::request::{CredentialRef, Secret};

/// Secrets kept outside the database: the OS keychain, or the file vault
/// on headless installs (ARCHITECTURE §6, §12.3): the key that seals
/// request contexts, and the manual proxy's password.
#[async_trait]
pub trait CredentialPort: Send + Sync {
    /// The secret stored under `reference`; `None` when there is none.
    async fn fetch(&self, reference: &CredentialRef) -> Result<Option<Secret>, CredentialError>;

    /// Stores `secret` under `reference`, which must hold none: an entry
    /// already there stays as it is and the call fails with `Exists`.
    async fn create(&self, reference: &CredentialRef, secret: &Secret) -> Result<(), CredentialError>;

    /// Stores `secret` under `reference`, in place of any entry there.
    async fn replace(&self, reference: &CredentialRef, secret: &Secret) -> Result<(), CredentialError>;

    /// Removes the entry stored under exactly `reference`, never one that
    /// only looks like it; `Ok` when there is none.
    async fn delete(&self, reference: &CredentialRef) -> Result<(), CredentialError>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CredentialErrorKind {
    /// The store is locked, refused the call, or is missing.
    Unavailable,
    /// `create` found an entry under the reference.
    Exists,
    /// The store holds something under the reference it cannot hand back
    /// as a secret: more than one entry, or one that is not text. Unlocking
    /// the store does not change it.
    Unreadable,
}

/// The credential store could not be reached or refused the call. It never
/// carries the secret.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CredentialError {
    pub reference: CredentialRef,
    pub kind: CredentialErrorKind,
    pub message: String,
}

impl CredentialError {
    pub fn new(reference: &CredentialRef, message: impl Into<String>) -> Self {
        Self {
            reference: reference.clone(),
            kind: CredentialErrorKind::Unavailable,
            message: message.into(),
        }
    }

    pub fn unreadable(reference: &CredentialRef, message: impl Into<String>) -> Self {
        Self {
            kind: CredentialErrorKind::Unreadable,
            ..Self::new(reference, message)
        }
    }

    pub fn exists(reference: &CredentialRef) -> Self {
        Self {
            kind: CredentialErrorKind::Exists,
            ..Self::new(reference, "an entry of that name is already stored")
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
