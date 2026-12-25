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

/// `Debug` prints a placeholder, so secrets are redacted by type.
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

/// It can name private pages, so `Debug` redacts it like a [`Secret`].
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

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CredentialRef(pub String);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Credentials {
    pub login: Login,
    pub can_send_unencrypted: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Login {
    Password {
        user_name: Secret,
        password: Secret,
    },
    /// Sent as `Authorization: Bearer`.
    Bearer(Secret),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SecretKind {
    Cookies,
    Headers,
    Credentials,
    Answers,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RequestContext {
    pub cookies: Option<Secret>,
    /// Values may carry tokens, so all are secret.
    pub headers: Vec<(String, Secret)>,
    pub referrer: Option<Referrer>,
    pub user_agent: Option<String>,
    pub credentials: Option<Credentials>,
    pub answers: Vec<(String, Secret)>,
    pub plugin: PluginValues,
    pub origin: Option<url::Origin>,
}

impl RequestContext {
    #[must_use]
    pub fn bound_to(self, input: &Locator) -> Self {
        Self {
            origin: Some(input.origin()),
            ..self
        }
    }

    pub fn is_bound_to(&self, url: &Url) -> bool {
        self.origin.as_ref() == Some(&url.origin())
    }

    /// Every field is named, so a new one must be sorted into secret or not before
    /// it builds.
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

    #[must_use]
    pub fn without_secrets(&self) -> Self {
        self.split().0
    }

    pub fn held_secrets(&self) -> Vec<SecretKind> {
        self.split().1
    }

    pub fn holds_secrets(&self) -> bool {
        !self.held_secrets().is_empty()
    }

    pub fn is_empty(&self) -> bool {
        let is_unsent = self.referrer.is_none() && self.user_agent.is_none();
        is_unsent && !self.holds_secrets() && self.plugin.is_empty()
    }

    pub fn answers_for(&self, resolver: &str) -> FieldPairs {
        let mut answers = self.plugin.answers_for(resolver);
        answers.retain(|(id, _)| !self.answers.iter().any(|(given, _)| given == id));
        answers.extend(self.answers.iter().cloned());
        answers
    }

    pub fn step_options_for(&self, step: &str) -> FieldPairs {
        self.plugin.step_options_for(step)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceRef {
    pub id: SourceId,
    pub resource: ResourceId,
    pub locator: Locator,
    pub state: Option<SourceState>,
}

/// Stored encrypted with the request context, so `Debug` shows only the length.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct SourceState(pub Vec<u8>);

impl fmt::Debug for SourceState {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "SourceState({} bytes)", self.0.len())
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RequestOptions {
    pub read_timeout: Option<Duration>,
    pub insecure_hosts: InsecureHosts,
    pub proxy: ProxySettings,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RangeRequest {
    pub source: SourceRef,
    pub context: RequestContext,
    pub options: RequestOptions,
    pub range: Range<u64>,
    pub validator: Option<Validator>,
}

impl RangeRequest {
    pub const OPEN_END: u64 = u64::MAX;

    pub fn is_open_ended(&self) -> bool {
        self.range.end == Self::OPEN_END
    }
}
