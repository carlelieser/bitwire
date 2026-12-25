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

/// Adapters only classify; retry policy lives in the core.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Retry {
    Transient,
    TransientAfter(Duration),
    ChangeSource,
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

    /// Cleaned again after the cut, so a cut never parts a joiner from what it joins.
    pub fn shown_realm(raw: &str) -> Option<String> {
        let head: String = invisible::keep(raw).chars().take(Self::MAX_REALM_CHARS).collect();
        Some(text::shown(&head)).filter(|realm| !realm.is_empty())
    }
}

/// Boxed so the failure stays small.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReplyMessage(pub String);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AdapterFailure {
    pub kind: JobErrorKind,
    pub retry: Retry,
    pub message: String,
    pub status: Option<u16>,
    pub detail: Option<FailureDetail>,
    pub storage: Option<StorageFault>,
    /// Boxed, as few failures have one.
    pub challenge: Option<Box<AuthChallenge>>,
    /// Boxed, as most failures have none.
    pub response: Option<Box<ProbeResponse>>,
    /// Without the operating system's text, for replies other than the job's log.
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

    #[must_use]
    pub fn with_reply_message(self, reply: String) -> Self {
        Self {
            reply_message: Some(Box::new(ReplyMessage(reply))),
            ..self
        }
    }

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

impl fmt::Display for AdapterFailure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InputForm(pub String);
