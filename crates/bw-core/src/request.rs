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
use crate::plugin::{FieldPairs, PluginValues};
use crate::proxy::ProxySettings;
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

/// A kind of secret a [`RequestContext`] holds: one that reaches only the
/// origin it is bound to. Listed in the order a refusal names them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SecretKind {
    Cookies,
    Headers,
    Credentials,
    Answers,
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
    /// What the add sent for the job's plugins. They go to plugins alone,
    /// never to a site, so no origin binds them and they are kept with
    /// what may reach any site.
    pub plugin: PluginValues,
    /// The origin its secrets were given for, the only one they reach;
    /// with none they reach no site.
    pub origin: Option<url::Origin>,
}

impl RequestContext {
    /// The context with its secrets bound to `input`'s origin.
    #[must_use]
    pub fn bound_to(self, input: &Locator) -> Self {
        Self {
            origin: Some(input.origin()),
            ..self
        }
    }

    /// Whether its cookies, headers, and every other secret may go to
    /// `url`: only when it is on the origin they are bound to.
    pub fn is_bound_to(&self, url: &Url) -> bool {
        self.origin.as_ref() == Some(&url.origin())
    }

    /// The context split into what may reach any site, the user agent and
    /// the referrer (which a request to another origin cuts to its
    /// origin), and the kinds of secret it holds, in [`SecretKind`]'s
    /// order. Every field is named, so one added to the context is sorted
    /// into secret or not before it builds.
    fn split(&self) -> (Self, Vec<SecretKind>) {
        let Self {
            cookies,
            headers,
            referrer,
            user_agent,
            credentials,
            answers,
            plugin,
            origin,
        } = self;
        let public = Self {
            cookies: None,
            headers: Vec::new(),
            referrer: referrer.clone(),
            user_agent: user_agent.clone(),
            credentials: None,
            answers: Vec::new(),
            plugin: plugin.clone(),
            origin: origin.clone(),
        };
        let kinds = [
            (SecretKind::Cookies, cookies.is_some()),
            (SecretKind::Headers, !headers.is_empty()),
            (SecretKind::Credentials, credentials.is_some()),
            (SecretKind::Answers, !answers.is_empty()),
        ];
        let held = kinds
            .into_iter()
            .filter_map(|(kind, is_held)| is_held.then_some(kind))
            .collect();
        (public, held)
    }

    /// The context with what may reach any site alone.
    #[must_use]
    pub fn without_secrets(&self) -> Self {
        self.split().0
    }

    /// The kinds of secret it holds, in [`SecretKind`]'s order.
    pub fn held_secrets(&self) -> Vec<SecretKind> {
        self.split().1
    }

    pub fn holds_secrets(&self) -> bool {
        !self.held_secrets().is_empty()
    }

    /// Whether it holds nothing to send or to keep, wherever it is bound.
    pub fn is_empty(&self) -> bool {
        let is_unsent = self.referrer.is_none() && self.user_agent.is_none();
        is_unsent && !self.holds_secrets() && self.plugin.is_empty()
    }

    /// What `request-context.answers` holds for `resolver`: the add
    /// dialog's answers for it, each replaced by a `needs-input` answer of
    /// the same field id, then that form's other answers (PLUGINS §5.2).
    pub fn answers_for(&self, resolver: &str) -> FieldPairs {
        let mut answers = self.plugin.answers_for(resolver);
        answers.retain(|(id, _)| !self.answers.iter().any(|(given, _)| given == id));
        answers.extend(self.answers.iter().cloned());
        answers
    }

    /// What `step-input.options` holds for `step` from the add.
    pub fn step_options_for(&self, step: &str) -> FieldPairs {
        self.plugin.step_options_for(step)
    }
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
    /// The proxy each new connection goes through, unless its host
    /// bypasses it.
    pub proxy: ProxySettings,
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
