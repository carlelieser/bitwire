use std::fmt;
use std::time::Duration;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::StorageFault;
use crate::bounded::OriginText;
use crate::job::JobErrorKind;
use crate::response::ProbeResponse;
use crate::text::{self, invisible};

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
    /// A file or a link has the torrent's folder name, which no policy
    /// replaces.
    FileInTheWay,
    /// Every numbered name of the job's, up to `(9999)`, is taken in its
    /// folder.
    NamesExhausted,
    /// The server asked for a sign-in the job has no credentials for, or
    /// none of a kind it offered.
    SignInNeeded,
    /// The server asked for a sign-in the job's credentials may not go
    /// to: another origin than their link's, or `http` without
    /// `allowUnencrypted`. New ones would not be sent either.
    SignInNotSent,
    /// The server refused the job's credentials.
    SignInRejected,
    /// A proxy asked for a sign-in (`407`); proxies sign in with their own
    /// settings (F-2.5), never with the job's credentials.
    ProxySignInNeeded,
    /// The proxy could not be reached: refused, not found, or silent
    /// (F-2.5).
    ProxyUnreachable,
    /// Manual proxy mode has no host or port, so nothing that would use
    /// the proxy connects (F-2.5). Carries no host.
    ProxyNotSet,
    /// The proxy would not connect to the target, or answered with a
    /// header that is not its protocol's or is past its bound (F-2.5).
    ProxyRefused,
    /// With `tls`: TLS with an `https` proxy failed, not with the target
    /// (F-2.5).
    Proxy,
    /// A saved link names a file on another machine, which opening would
    /// send the person's sign-in to (#511).
    NetworkPath,
}

impl FailureDetail {
    pub const ALL: [Self; 18] = [
        Self::UnresolvedHost,
        Self::UntrustedCertificate,
        Self::CredentialsUnavailable,
        Self::CredentialsUnreadable,
        Self::ConflictSkip,
        Self::ConflictFail,
        Self::FolderInTheWay,
        Self::FileInTheWay,
        Self::NamesExhausted,
        Self::SignInNeeded,
        Self::SignInNotSent,
        Self::SignInRejected,
        Self::ProxySignInNeeded,
        Self::ProxyUnreachable,
        Self::ProxyNotSet,
        Self::ProxyRefused,
        Self::Proxy,
        Self::NetworkPath,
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
            Self::FileInTheWay => "file_in_the_way",
            Self::NamesExhausted => "names_exhausted",
            Self::SignInNeeded => "sign_in_needed",
            Self::SignInNotSent => "sign_in_not_sent",
            Self::SignInRejected => "sign_in_rejected",
            Self::ProxySignInNeeded => "proxy_sign_in_needed",
            Self::ProxyUnreachable => "proxy_unreachable",
            Self::ProxyNotSet => "proxy_not_set",
            Self::ProxyRefused => "proxy_refused",
            Self::Proxy => "proxy",
            Self::NetworkPath => "network_path",
        }
    }

    /// The detail with this wire name.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|detail| detail.name() == name)
    }
}

/// A way of signing in to a server that Bitwire can answer (RFC 9110 §11).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AuthScheme {
    /// With a user name and password (RFC 7617).
    Basic,
    /// With a user name and password, which never cross the network (RFC 7616).
    Digest,
    /// With a token (RFC 6750).
    Bearer,
}

/// How a server asked for a sign-in, for a client to ask the person.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AuthChallenge {
    /// The origin that asked (`https://files.example.com`), which may be a
    /// redirect's rather than the link's own.
    pub origin: OriginText,
    /// The schemes the server offered that Bitwire answers, in the
    /// server's order and without repeats; empty when it offered none of them.
    pub schemes: Vec<AuthScheme>,
    /// The server's name for what it protects: its own text, to show as it
    /// is and never to act on. Cleaned by the rule for untrusted text
    /// (ARCHITECTURE §12.3) and cut to [`AuthChallenge::MAX_REALM_CHARS`]
    /// characters ([`AuthChallenge::shown_realm`]); absent when it gave none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub realm: Option<String>,
}

impl AuthChallenge {
    pub const MAX_REALM_CHARS: usize = 128;

    /// The realm a server sent, as every client shows it: the rule for
    /// untrusted text ([`text::shown`]), cut to `MAX_REALM_CHARS`
    /// characters, and the rule again, so a cut never leaves a joiner parted
    /// from what it joins; `None` when nothing is left.
    pub fn shown_realm(raw: &str) -> Option<String> {
        let head: String = invisible::keep(raw).chars().take(Self::MAX_REALM_CHARS).collect();
        Some(text::shown(&head)).filter(|realm| !realm.is_empty())
    }
}

/// A failure's message for a reply, boxed so the failure stays small.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReplyMessage(pub String);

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
    /// How the server asked for a sign-in, for a failure of kind
    /// `auth_required`; boxed, as few failures have one.
    pub challenge: Option<Box<AuthChallenge>>,
    /// What the server answered, redacted, for a failure that has an answer
    /// to show; boxed, as most failures have none.
    pub response: Option<Box<ProbeResponse>>,
    /// `message` without the operating system's own error text, for a
    /// reply that is not a job's own log (#294); `None` when `message`
    /// holds none.
    pub reply_message: Option<Box<ReplyMessage>>,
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
            challenge: None,
            response: None,
            reply_message: None,
        }
    }

    /// The failure with `reply` as the message a reply to a caller shows.
    #[must_use]
    pub fn with_reply_message(self, reply: String) -> Self {
        Self {
            reply_message: Some(Box::new(ReplyMessage(reply))),
            ..self
        }
    }

    /// The failure as a reply to a caller shows it: its message without
    /// the operating system's text.
    #[must_use]
    pub fn for_reply(self) -> Self {
        match self.reply_message {
            Some(message) => Self {
                message: message.0,
                reply_message: None,
                ..self
            },
            None => self,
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
    pub fn with_challenge(self, challenge: AuthChallenge) -> Self {
        Self {
            challenge: Some(Box::new(challenge)),
            ..self
        }
    }

    #[must_use]
    pub fn with_response(self, response: ProbeResponse) -> Self {
        Self {
            response: Some(Box::new(response)),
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
