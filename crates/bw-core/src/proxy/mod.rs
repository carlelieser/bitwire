//! Which proxy a connection goes through (FEATURES F-2.5, ARCHITECTURE
//! §12.3): the mode, the manual proxy, and the hosts that bypass it.

mod bypass;

use std::fmt;
use std::net::IpAddr;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use url::Host;

use crate::text_bounds::MAX_HOST_BYTES;

pub use bypass::{Bypass, InvalidBypass, MAX_BYPASS_ENTRIES, is_loopback, is_loopback_name};

/// Where the engine takes its proxy from (`proxy.mode`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum ProxyMode {
    /// The operating system's proxy settings, including a PAC script.
    #[default]
    System,
    /// The proxy `proxy.manual.*` names.
    Manual,
    /// Every connection goes direct.
    None,
}

/// How the engine talks to a manual proxy (`proxy.manual.type`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum ProxyKind {
    /// HTTP over plain TCP: a plain-http target's requests in absolute
    /// form, and a `CONNECT` tunnel for an `https` target.
    #[default]
    Http,
    /// The same over TLS to the proxy, its certificate always checked.
    Https,
    /// SOCKS5 (RFC 1928).
    Socks5,
}

/// What changed the proxy so that the engine deleted its saved password
/// (`proxy.passwordRemoved`, A-105, P-124).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum PasswordRemoved {
    /// A write to the settings: `settings.patch` or `settings.reset`.
    Write,
    /// A managed policy, a variable, or a flag, found as the engine started.
    FixedLayer,
}

/// A proxy the person named, ready to connect to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ManualProxy {
    pub kind: ProxyKind,
    pub host: Host<String>,
    pub port: u16,
    /// For `socks5`: the proxy looks up the target's name, so it is never
    /// looked up here. HTTP `CONNECT` always names the target.
    pub remote_dns: bool,
}

/// What a connection's proxy comes from.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum ProxyUse {
    /// The system's proxy. Not built yet (F-2.5): connections go direct, as
    /// before proxies existed.
    #[default]
    System,
    Manual(ManualProxy),
    /// Manual mode without a host or port: a connection the proxy would
    /// carry fails as `network` / `proxy_not_set` without connecting;
    /// loopback and bypassed hosts still go direct (ARCHITECTURE §12.4).
    Unusable,
    None,
}

/// The proxy settings a connection is made under.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProxySettings {
    pub using: ProxyUse,
    pub bypass: Bypass,
}

/// How one connection reaches its target.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Route {
    Direct,
    Through(ManualProxy),
    /// None: the connection fails without connecting.
    Unusable,
}

impl ProxySettings {
    /// The route to `target`, decided on its name or address before any
    /// lookup: loopback and bypassed hosts go direct, under an unusable
    /// proxy too; any other goes through the proxy, or nowhere when it is
    /// unusable.
    pub fn route_for<S: AsRef<str>>(&self, target: &Host<S>) -> Route {
        let proxy = match &self.using {
            ProxyUse::Manual(proxy) => Some(proxy),
            ProxyUse::Unusable => None,
            ProxyUse::System | ProxyUse::None => return Route::Direct,
        };
        if is_loopback(target) || self.bypass.covers(target) {
            return Route::Direct;
        }
        proxy.map_or(Route::Unusable, |proxy| Route::Through(proxy.clone()))
    }
}

/// The manual proxy's key a refused setting is about (`data.field`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProxyField {
    Host,
    Port,
}

/// A proxy host that is not one host name or IP address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InvalidProxyHost;

impl fmt::Display for InvalidProxyHost {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "is not a host name or IP address of at most {MAX_HOST_BYTES} bytes"
        )
    }
}

impl std::error::Error for InvalidProxyHost {}

/// `text` as a proxy's host: a name in lower case with IDNA applied, or an
/// IP address, with or without the brackets of an IPv6 one.
pub fn proxy_host(text: &str) -> Result<Host<String>, InvalidProxyHost> {
    if let Ok(address) = text.parse::<IpAddr>() {
        return Ok(match address {
            IpAddr::V4(address) => Host::Ipv4(address),
            IpAddr::V6(address) => Host::Ipv6(address),
        });
    }
    let host = bypass::exact_host(text).ok_or(InvalidProxyHost)?;
    let is_short = host.to_string().len() <= MAX_HOST_BYTES;
    is_short.then_some(host).ok_or(InvalidProxyHost)
}
