use std::fmt;
use std::time::Duration;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::StorageFault;
use crate::bounded::OriginText;
use crate::job::JobErrorKind;
use crate::response::ProbeResponse;
use crate::text::{self, invisible};

mod detail;

pub use detail::FailureDetail;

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
