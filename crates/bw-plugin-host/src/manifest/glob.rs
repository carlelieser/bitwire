//! URL globs (`match`) and host globs (capability `hosts`). A `*` in a URL
//! glob's path matches any run of characters, `/` included; a host pattern
//! is a host in canonical form, `*.` before a domain of two or more labels
//! for its subdomains, or `*` for every host (PLUGINS §4).

use std::fmt;

use bw_core::locator::Handles;
use url::{Position, Url};

use super::host::{Host, HostKind};

/// The longest DNS label and name, in bytes.
const MAX_LABEL_BYTES: usize = 63;
const MAX_NAME_BYTES: usize = 253;
/// The fewest labels after `*.`, so `*.com` covers no top-level domain.
const MIN_WILDCARD_LABELS: usize = 2;

/// Which hosts a pattern covers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HostGlob {
    Any,
    /// The domain's subdomains, not the domain itself.
    Subdomains(Host),
    Exact(Host),
}

impl HostGlob {
    pub fn parse(text: &str) -> Option<Self> {
        if text == "*" {
            return Some(Self::Any);
        }
        if let Some(rest) = text.strip_prefix("*.") {
            let base = canonical(rest).filter(|base| base.kind() == HostKind::Domain)?;
            let is_wide = rest.split('.').count() >= MIN_WILDCARD_LABELS;
            return is_wide.then_some(Self::Subdomains(base));
        }
        canonical(text).map(Self::Exact)
    }

    pub fn covers(&self, host: &Host) -> bool {
        match self {
            Self::Any => true,
            Self::Exact(name) => host == name,
            Self::Subdomains(base) => {
                host.kind() == HostKind::Domain && is_below(host.as_str(), base.as_str())
            }
        }
    }
}

fn is_below(host: &str, base: &str) -> bool {
    host.strip_suffix(base)
        .is_some_and(|prefix| prefix.len() > 1 && prefix.ends_with('.'))
}

/// `text` when it is a domain or dotted IPv4 address written as PLUGINS §4
/// reads it, so `0x7f.1`, `Example.com`, or `a..b` is no pattern.
fn canonical(text: &str) -> Option<Host> {
    let is_charset = text
        .bytes()
        .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || b"-.".contains(&byte));
    let is_sized =
        text.len() <= MAX_NAME_BYTES && text.split('.').all(|label| label.len() <= MAX_LABEL_BYTES);
    let host = Host::parse(text).filter(|host| host.as_str() == text)?;
    (is_charset && is_sized).then_some(host)
}

impl fmt::Display for HostGlob {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Any => formatter.write_str("*"),
            Self::Subdomains(base) => write!(formatter, "*.{base}"),
            Self::Exact(host) => write!(formatter, "{host}"),
        }
    }
}

/// A manifest `match` entry such as `https://github.com/*/*/releases/*`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UrlGlob {
    text: String,
    scheme: String,
    host: HostGlob,
    port: Option<u16>,
    /// The path and query pattern; `None` matches every path.
    rest: Option<String>,
}

impl UrlGlob {
    pub fn parse(text: &str) -> Option<Self> {
        let (scheme, after) = text.split_once("://")?;
        if !is_scheme(scheme) {
            return None;
        }
        let (authority, rest) = match after.find('/') {
            Some(at) => (&after[..at], Some(&after[at..])),
            None => (after, None),
        };
        let (host, port) = split_port(authority)?;
        let is_printable = rest.is_none_or(|rest| rest.bytes().all(|byte| byte.is_ascii_graphic()));
        if !is_printable {
            return None;
        }
        Some(Self {
            text: text.to_owned(),
            scheme: scheme.to_owned(),
            host: HostGlob::parse(host)?,
            port,
            rest: rest.map(str::to_owned),
        })
    }

    /// `Host` when the glob names a host, `Scheme` when it is scheme-only
    /// (ARCHITECTURE §6.6); `No` when the URL does not match.
    pub fn handles(&self, url: &Url) -> Handles {
        if !self.is_match(url) {
            return Handles::No;
        }
        match self.host {
            HostGlob::Any => Handles::Scheme,
            _ => Handles::Host,
        }
    }

    pub fn is_match(&self, url: &Url) -> bool {
        let is_host = Host::of_url(url).is_some_and(|host| self.host.covers(&host));
        let is_origin = url.scheme() == self.scheme
            && is_host
            && self
                .port
                .is_none_or(|port| url.port_or_known_default() == Some(port));
        let tail = &url[Position::BeforePath..Position::AfterQuery];
        is_origin && self.rest.as_deref().is_none_or(|rest| wildcard(rest, tail))
    }

    pub fn as_str(&self) -> &str {
        &self.text
    }
}

fn split_port(authority: &str) -> Option<(&str, Option<u16>)> {
    match authority.rsplit_once(':') {
        Some((host, port)) => Some((host, Some(port.parse().ok()?))),
        None => Some((authority, None)),
    }
}

fn is_scheme(text: &str) -> bool {
    let mut bytes = text.bytes();
    let is_first_letter = bytes.next().is_some_and(|byte| byte.is_ascii_lowercase());
    let is_rest_valid =
        bytes.all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || b"+.-".contains(&byte));
    is_first_letter && is_rest_valid
}

/// Whether `text` matches `pattern`, where `*` matches any run of bytes.
fn wildcard(pattern: &str, text: &str) -> bool {
    let (pattern, text) = (pattern.as_bytes(), text.as_bytes());
    let (mut at_pattern, mut at_text) = (0, 0);
    let mut resume: Option<(usize, usize)> = None;
    while at_text < text.len() {
        match pattern.get(at_pattern) {
            Some(b'*') => {
                resume = Some((at_pattern, at_text));
                at_pattern += 1;
            }
            Some(byte) if *byte == text[at_text] => (at_pattern, at_text) = (at_pattern + 1, at_text + 1),
            _ => match resume {
                Some((star, from)) => {
                    (at_pattern, at_text, resume) = (star + 1, from + 1, Some((star, from + 1)))
                }
                None => return false,
            },
        }
    }
    pattern[at_pattern..].iter().all(|byte| *byte == b'*')
}
