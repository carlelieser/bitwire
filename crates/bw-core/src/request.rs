//! What a request carries besides its URL, and the range requests built from it.

use std::fmt;
use std::ops::Range;
use std::time::Duration;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use url::Url;
use zeroize::Zeroize;

use crate::ids::{ResourceId, SourceId};
use crate::insecure_hosts::InsecureHosts;
use crate::locator::Locator;
use crate::validator::Validator;

/// A value that must never reach logs. `Debug` prints a placeholder, so
/// secrets are redacted by type (ARCHITECTURE §12.2). On the wire it is a
/// plain string.
#[derive(Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(transparent)]
#[schemars(description = "A secret: stored encrypted, never logged or reported back.")]
pub struct Secret(String);

impl Secret {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    pub fn expose(&self) -> &str {
        &self.0
    }
}

/// The value is overwritten when the secret is dropped.
impl Drop for Secret {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Secret(<redacted>)")
    }
}

/// The page a download was linked from. It can name private pages, so it
/// is redacted from `Debug` like a [`Secret`]; it reads as the URL.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct Referrer(Url);

impl Referrer {
    pub fn new(url: Url) -> Self {
        Self(url)
    }
}

impl std::ops::Deref for Referrer {
    type Target = Url;

    fn deref(&self) -> &Url {
        &self.0
    }
}

impl fmt::Debug for Referrer {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Referrer(<redacted>)")
    }
}

/// A reference to a secret held by `CredentialPort`, never the secret itself.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CredentialRef(pub String);

/// How a job signs in to the origin of its own input (F-2.6): sent only
/// once the server asks, and never to another origin.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Credentials {
    pub login: Login,
    /// Whether they may go to an `http` origin, where anyone on the way
    /// can read them.
    pub can_send_unencrypted: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Login {
    /// Sent with HTTP Digest or Basic, as the server asks.
    Password { user_name: Secret, password: Secret },
    /// Sent as `Authorization: Bearer`.
    Bearer(Secret),
}

/// Cookies, headers, referrer, user agent, credentials, and plugin answers
/// attached to a job. Stored encrypted at rest (ARCHITECTURE §5).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RequestContext {
    /// The `Cookie` header value captured for the job's site.
    pub cookies: Option<Secret>,
    /// Extra headers; values may carry tokens, so all are secret.
    pub headers: Vec<(String, Secret)>,
    pub referrer: Option<Referrer>,
    pub user_agent: Option<String>,
    pub credentials: Option<Credentials>,
    /// Answers to a plugin's `needs-input` form, by field id.
    pub answers: Vec<(String, Secret)>,
}

/// One way to fetch a resource.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceRef {
    pub id: SourceId,
    pub resource: ResourceId,
    pub locator: Locator,
    /// Adapter state from the last probe, passed back on every open (PLUGINS §5.2).
    pub state: Option<SourceState>,
}

/// Opaque bytes an adapter keeps per source. Stored encrypted with the
/// request context, so `Debug` shows only the length.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct SourceState(pub Vec<u8>);

impl fmt::Debug for SourceState {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "SourceState({} bytes)", self.0.len())
    }
}

/// How the engine has a request made, from its settings when the attempt
/// starts. Unlike the [`RequestContext`], it belongs to no job and is never
/// stored (PLUGINS `request-options`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RequestOptions {
    /// How long the server may send nothing while the response or the next
    /// body bytes are due before the request fails; `None` waits forever.
    pub read_timeout: Option<Duration>,
    /// Hosts whose certificate chain and name are not checked. Each hop of
    /// a redirect is matched on its own host.
    pub insecure_hosts: InsecureHosts,
}

/// A byte range to open from one source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RangeRequest {
    pub source: SourceRef,
    pub context: RequestContext,
    pub options: RequestOptions,
    /// `end` is [`RangeRequest::OPEN_END`] when the size is unknown.
    pub range: Range<u64>,
    pub validator: Option<Validator>,
}

impl RangeRequest {
    pub const OPEN_END: u64 = u64::MAX;

    pub fn is_open_ended(&self) -> bool {
        self.range.end == Self::OPEN_END
    }
}
