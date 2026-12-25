//! Loopback always goes direct, listed or not.

use std::fmt;
use std::net::IpAddr;
use std::sync::Arc;

use url::Host;

pub const MAX_BYPASS_ENTRIES: usize = 256;

const NOT_IN_A_HOST: [char; 5] = [':', '/', '?', '#', '@'];

#[derive(Clone, Debug, PartialEq, Eq)]
enum Entry {
    Host(String),
    Domain(String),
    Address(IpAddr),
    Range(IpAddr, u8),
}

#[derive(Clone, Default, PartialEq, Eq)]
pub struct Bypass(Arc<Vec<(String, Entry)>>);

/// An entry is named by its place in the list, from 1, as what it holds is the
/// person's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InvalidBypass {
    Entry { position: usize, reason: &'static str },
    TooMany,
}

impl fmt::Display for InvalidBypass {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Entry { position, reason } => write!(formatter, "entry {position} {reason}"),
            Self::TooMany => write!(formatter, "has more than {MAX_BYPASS_ENTRIES} entries"),
        }
    }
}

impl std::error::Error for InvalidBypass {}

impl Bypass {
    pub fn parse<'a>(entries: impl IntoIterator<Item = &'a str>) -> Result<Self, InvalidBypass> {
        let mut kept: Vec<(String, Entry)> = Vec::new();
        for (index, text) in entries.into_iter().enumerate() {
            if index == MAX_BYPASS_ENTRIES {
                return Err(InvalidBypass::TooMany);
            }
            let parsed = entry(text).map_err(|reason| InvalidBypass::Entry {
                position: index + 1,
                reason,
            })?;
            if !kept.contains(&parsed) {
                kept.push(parsed);
            }
        }
        Ok(Self(Arc::new(kept)))
    }

    pub fn entries(&self) -> impl Iterator<Item = &str> {
        self.0.iter().map(|(text, _)| text.as_str())
    }

    /// Nothing is looked up, so a name matches only name entries.
    pub fn covers<S: AsRef<str>>(&self, target: &Host<S>) -> bool {
        self.0.iter().any(|(_, entry)| matches(entry, target))
    }
}

impl fmt::Debug for Bypass {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_list().entries(self.entries()).finish()
    }
}

pub fn is_loopback<S: AsRef<str>>(target: &Host<S>) -> bool {
    match address_of(target) {
        Some(address) => address.is_loopback(),
        None => is_loopback_name(target),
    }
}

/// RFC 6761 §6.3 reserves these for this machine whatever a resolver answers.
pub fn is_loopback_name<S: AsRef<str>>(target: &Host<S>) -> bool {
    name_of(target).is_some_and(|name| is_under(name, "localhost"))
}

fn matches<S: AsRef<str>>(entry: &Entry, target: &Host<S>) -> bool {
    match (entry, name_of(target), address_of(target)) {
        (Entry::Host(host), Some(name), _) => name == host,
        (Entry::Domain(domain), Some(name), _) => is_under(name, domain),
        (Entry::Address(listed), _, Some(address)) => *listed == address,
        (Entry::Range(network, length), _, Some(address)) => in_range(address, *network, *length),
        _ => false,
    }
}

fn name_of<S: AsRef<str>>(target: &Host<S>) -> Option<&str> {
    match target {
        Host::Domain(name) => Some(name.as_ref().trim_end_matches('.')),
        _ => None,
    }
}

fn address_of<S: AsRef<str>>(target: &Host<S>) -> Option<IpAddr> {
    match target {
        Host::Domain(_) => None,
        Host::Ipv4(address) => Some(IpAddr::V4(*address)),
        Host::Ipv6(address) => Some(IpAddr::V6(*address).to_canonical()),
    }
}

fn is_under(name: &str, domain: &str) -> bool {
    let head = name.strip_suffix(domain);
    head.is_some_and(|head| head.is_empty() || head.ends_with('.'))
}

fn in_range(address: IpAddr, network: IpAddr, length: u8) -> bool {
    let bits = |address: IpAddr| match address {
        IpAddr::V4(v4) => u128::from(u32::from(v4)) << 96,
        IpAddr::V6(v6) => u128::from(v6),
    };
    if address.is_ipv4() != network.is_ipv4() {
        return false;
    }
    let mask = u128::MAX.checked_shl(128 - u32::from(length)).unwrap_or(0);
    bits(address) & mask == bits(network) & mask
}

fn entry(text: &str) -> Result<(String, Entry), &'static str> {
    if let Some((network, length)) = text.split_once('/') {
        let range = cidr(network, length).ok_or("is not an address range")?;
        return Ok((format!("{}/{}", range.0, range.1), Entry::Range(range.0, range.1)));
    }
    if let Some(address) = bare_address(text).map(|address| address.to_canonical()) {
        return Ok((address.to_string(), Entry::Address(address)));
    }
    let (prefix, rest) = match text.strip_prefix("*.") {
        Some(rest) => ("*.", rest),
        None => text.strip_prefix('.').map_or(("", text), |rest| (".", rest)),
    };
    let Some(Host::Domain(name)) = exact_host(rest.strip_suffix('.').unwrap_or(rest)) else {
        return Err("is not a host, a *.domain, an address, or an address range");
    };
    let written = format!("{prefix}{name}");
    let kept = if prefix.is_empty() {
        Entry::Host(name)
    } else {
        Entry::Domain(name)
    };
    Ok((written, kept))
}

fn cidr(network: &str, length: &str) -> Option<(IpAddr, u8)> {
    let network: IpAddr = network.parse().ok()?;
    let length: u8 = length.parse().ok()?;
    let most = if network.is_ipv4() { 32 } else { 128 };
    if length > most {
        return None;
    }
    let mapped = match network {
        IpAddr::V6(v6) => v6.to_ipv4_mapped().filter(|_| length >= 96),
        IpAddr::V4(_) => None,
    };
    Some(mapped.map_or((network, length), |v4| (IpAddr::V4(v4), length - 96)))
}

fn bare_address(text: &str) -> Option<IpAddr> {
    let unbracketed = text.strip_prefix('[').and_then(|rest| rest.strip_suffix(']'));
    unbracketed.unwrap_or(text).parse().ok()
}

pub(super) fn exact_host(text: &str) -> Option<Host<String>> {
    let has_more = !text.starts_with('[') && text.contains(NOT_IN_A_HOST);
    if text.is_empty() || has_more {
        return None;
    }
    let host = Host::parse(text).ok()?;
    match &host {
        Host::Domain(name) if !is_plain_domain(name) => None,
        _ => Some(host),
    }
}

fn is_plain_domain(name: &str) -> bool {
    name.split('.').all(|label| {
        let is_plain = |character: char| character.is_ascii_alphanumeric() || matches!(character, '-' | '_');
        !label.is_empty() && label.chars().all(is_plain)
    })
}
