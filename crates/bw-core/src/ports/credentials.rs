use std::fmt;

use async_trait::async_trait;

use crate::request::{CredentialRef, Secret};

#[async_trait]
pub trait CredentialPort: Send + Sync {
    async fn fetch(&self, reference: &CredentialRef) -> Result<Option<Secret>, CredentialError>;

    /// Fails with `Exists` rather than replace an entry already there.
    async fn create(&self, reference: &CredentialRef, secret: &Secret) -> Result<(), CredentialError>;

    async fn replace(&self, reference: &CredentialRef, secret: &Secret) -> Result<(), CredentialError>;

    /// Only exactly `reference`, never one that only looks like it.
    async fn delete(&self, reference: &CredentialRef) -> Result<(), CredentialError>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CredentialErrorKind {
    Unavailable,
    Exists,
    /// More than one entry, or one that is not text; unlocking does not fix it.
    Unreadable,
}

/// Never carries the secret.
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
