use std::fmt;
use std::time::Duration;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::StorageFault;
use crate::job::JobErrorKind;

/// How the core retries after an adapter error. Retry policy lives in the
/// core, so adapters only classify (ARCHITECTURE §6.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Retry {
    /// Back off and retry the same source.
    Transient,
    /// Retry the same source after the given delay (`Retry-After`).
    TransientAfter(Duration),
    /// Demote this source and try another.
    ChangeSource,
    /// Do not retry; the job fails.
    Fatal,
}

/// What went wrong, beyond the kind, for a client to word the failure
/// itself (FEATURES §5 "Engine errors").
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FailureDetail {
    /// The host's name did not resolve to an address.
    UnresolvedHost,
    /// The server's certificate does not chain to a trusted root.
    UntrustedCertificate,
    /// The credential store is locked, refused access, or missing; the job
    /// can run once it is available again.
    CredentialsUnavailable,
    /// The key that seals request contexts is missing or malformed, the
    /// store holds it in a form it cannot hand back, or the job's saved
    /// context does not open with it.
    CredentialsUnreadable,
    /// A file has the job's name, and the job's `skip` policy keeps it.
    ConflictSkip,
    /// A file has the job's name, and the job's `fail` policy keeps it.
    ConflictFail,
    /// A folder has the job's name, which no policy replaces.
    FolderInTheWay,
}

impl FailureDetail {
    pub const ALL: [Self; 7] = [
        Self::UnresolvedHost,
        Self::UntrustedCertificate,
        Self::CredentialsUnavailable,
        Self::CredentialsUnreadable,
        Self::ConflictSkip,
        Self::ConflictFail,
        Self::FolderInTheWay,
    ];

    /// The wire name used by the RPC API.
    pub fn name(self) -> &'static str {
        match self {
            Self::UnresolvedHost => "unresolved_host",
            Self::UntrustedCertificate => "untrusted_certificate",
            Self::CredentialsUnavailable => "credentials_unavailable",
            Self::CredentialsUnreadable => "credentials_unreadable",
            Self::ConflictSkip => "conflict_skip",
            Self::ConflictFail => "conflict_fail",
            Self::FolderInTheWay => "folder_in_the_way",
        }
    }

    /// The detail with this wire name.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|detail| detail.name() == name)
    }
}

/// An adapter error: what the job fails with if retries run out, and how to retry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AdapterFailure {
    pub kind: JobErrorKind,
    pub retry: Retry,
    pub message: String,
    /// The HTTP status the server answered with, when it answered.
    pub status: Option<u16>,
    pub detail: Option<FailureDetail>,
    /// What went wrong on disk, for a failure of kind `storage`.
    pub storage: Option<StorageFault>,
}

impl AdapterFailure {
    pub fn new(kind: JobErrorKind, retry: Retry, message: impl Into<String>) -> Self {
        Self {
            kind,
            retry,
            message: message.into(),
            status: None,
            detail: None,
            storage: None,
        }
    }

    #[must_use]
    pub fn with_status(self, status: u16) -> Self {
        Self {
            status: Some(status),
            ..self
        }
    }

    #[must_use]
    pub fn with_detail(self, detail: FailureDetail) -> Self {
        Self {
            detail: Some(detail),
            ..self
        }
    }

    #[must_use]
    pub fn with_storage(self, storage: StorageFault) -> Self {
        Self {
            storage: Some(storage),
            ..self
        }
    }

    pub fn is_retryable(&self) -> bool {
        self.retry != Retry::Fatal
    }
}

/// The message alone: `kind` and `retry` are fields of their own.
impl fmt::Display for AdapterFailure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

/// A declarative form an adapter needs answered before it can continue
/// (`needs-input`, PLUGINS §5.5). The job pauses with `input_required`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InputForm(pub String);
