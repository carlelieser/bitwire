//! URL globs (`match`) and host globs (capability `hosts`). A `*` in a URL
//! glob's path matches any run of characters, `/` included; a host pattern
//! is a host name, `*.` before a host name for its subdomains, or `*` for
//! every host.

use std::fmt;

use bw_core::locator::Handles;
use url::{Position, Url};

/// Which hosts a pattern covers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HostGlob {
    Any,
    /// The host's subdomains, not the host itself.
    Subdomains(String),
    Exact(String),
}

impl HostGlob {
    pub fn parse(text: &str) -> Option<Self> {
        if text == "*" {
            return Some(Self::Any);
        }
        if let Some(rest) = text.strip_prefix("*.") {
            return is_host_name(rest).then(|| Self::Subdomains(rest.to_owned()));
        }
        is_host_name(text).then(|| Self::Exact(text.to_owned()))
    }

    pub fn covers(&self, host: &str) -> bool {
        let host = host.trim_end_matches('.').to_ascii_lowercase();
        match self {
            Self::Any => true,
            Self::Exact(name) => host == *name,
            Self::Subdomains(name) => host
                .strip_suffix(name.as_str())
                .is_some_and(|prefix| prefix.len() > 1 && prefix.ends_with('.')),
        }
    }
}

impl fmt::Display for HostGlob {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Any => formatter.write_str("*"),
            Self::Subdomains(name) => write!(formatter, "*.{name}"),
            Self::Exact(name) => formatter.write_str(name),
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
        let is_origin = url.scheme() == self.scheme
            && url.host_str().is_some_and(|host| self.host.covers(host))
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

fn is_host_name(text: &str) -> bool {
    let is_charset = text
        .bytes()
        .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || b"-.".contains(&byte));
    let has_empty_label = text.split('.').any(str::is_empty);
    is_charset && !has_empty_label && !text.is_empty()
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
