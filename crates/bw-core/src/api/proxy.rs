//! The manual proxy's password is written and never read back.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::proxy::ProxyKind;
use crate::request::Secret;

pub const MAX_PROXY_PASSWORD_BYTES: usize = 1024;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetProxyPasswordParams {
    /// 1 to 1,024 bytes, kept in the credential store in place of any saved before.
    pub password: Secret,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ResolveForParams {
    /// The URL the proxy would carry.
    pub url: String,
}

/// Which proxy applies to a URL (`proxy.resolveFor`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum ProxyRoute {
    /// The connection goes direct.
    Direct,
    /// The manual proxy, with its saved password when one is set.
    Manual {
        #[serde(rename = "type")]
        kind: ProxyKind,
        host: String,
        port: u16,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        user: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        password: Option<Secret>,
    },
    /// A manual proxy is set without a host or port, or with a user and no
    /// saved password: the connection fails closed, never direct.
    Unusable,
}
