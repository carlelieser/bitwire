//! The hosts whose certificates are not checked (`tls.insecure_hosts`,
//! NFR-S1). An entry is one exact host name or IP address, matched without
//! regard to case or port; it covers neither its subdomains nor any other
//! host, and wildcards and address ranges are refused.

use std::collections::BTreeSet;
use std::fmt;
use std::sync::Arc;

use url::{Host, Url};

/// Characters that make an entry more than a host: a scheme, port, path,
/// query, fragment, or user.
const NOT_IN_A_HOST: [char; 5] = [':', '/', '?', '#', '@'];

/// Host names in their canonical form: lowercase ASCII (IDNA applied), IPv4
/// in dotted decimal, IPv6 in brackets.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct InsecureHosts(Arc<BTreeSet<String>>);

/// An entry that is not one exact host, named by its place in the list,
/// from 1: what it holds is the person's, and the caller has it (A-123).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InvalidHost {
    pub position: usize,
    pub reason: &'static str,
}

impl fmt::Display for InvalidHost {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "entry {} {}", self.position, self.reason)
    }
}

impl std::error::Error for InvalidHost {}

impl InsecureHosts {
    /// Every entry in canonical form, duplicates once; refuses the first
    /// entry that is not one exact host.
    pub fn parse<'a>(entries: impl IntoIterator<Item = &'a str>) -> Result<Self, InvalidHost> {
        let names = entries
            .into_iter()
            .enumerate()
            .map(|(index, entry)| {
                canonical(entry).map_err(|reason| InvalidHost {
                    position: index + 1,
                    reason,
                })
            })
            .collect::<Result<BTreeSet<_>, _>>()?;
        Ok(Self(Arc::new(names)))
    }

    /// Whether `url`'s host is listed, by exact match.
    pub fn covers(&self, url: &Url) -> bool {
        url.host().is_some_and(|host| self.0.contains(&host.to_string()))
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The listed hosts in canonical form, sorted.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.0.iter().map(String::as_str)
    }
}

impl fmt::Debug for InsecureHosts {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_set().entries(self.names()).finish()
    }
}

/// `entry` as `Url::host` writes it, so lookups compare equal strings.
fn canonical(entry: &str) -> Result<String, &'static str> {
    if entry.is_empty() {
        return Err("is empty");
    }
    if entry.contains('*') {
        return Err("is a wildcard; list each host name");
    }
    let is_bracketed = entry.starts_with('[');
    if !is_bracketed && entry.contains(NOT_IN_A_HOST) {
        return Err("is not a host name alone, without a scheme, port, or path");
    }
    let host = Host::parse(entry).map_err(|_| "is not a host name or IP address")?;
    if let Host::Domain(name) = &host
        && !is_plain_domain(name)
    {
        return Err("is not a host name or IP address");
    }
    Ok(host.to_string())
}

/// Dot-separated labels of letters, digits, `-`, and `_`, none empty.
fn is_plain_domain(name: &str) -> bool {
    name.split('.').all(|label| {
        let is_plain = |character: char| character.is_ascii_alphanumeric() || matches!(character, '-' | '_');
        !label.is_empty() && label.chars().all(is_plain)
    })
}
