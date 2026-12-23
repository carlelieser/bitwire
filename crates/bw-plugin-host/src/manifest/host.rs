//! A host as PLUGINS §4 reads it, whatever the scheme: the host of an
//! `http` address, in Punycode and lower case, IPv4 in dotted form, IPv6 as
//! the WHATWG URL Standard serializes it, without one trailing dot. A host
//! with an empty label is no host.

use std::fmt;

use url::Url;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HostKind {
    Domain,
    Ipv4,
    Ipv6,
}

/// A canonical host; two addresses name one place when their hosts are equal.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Host {
    /// The canonical text; an IPv6 address in brackets.
    text: String,
    kind: HostKind,
}

impl Host {
    /// The host of `url`, its text as typed read as an `http` address's
    /// host would be, never decoded first.
    pub fn of_url(url: &Url) -> Option<Self> {
        Self::parse(url.host_str()?)
    }

    /// `text` read as the host of `http://<text>/`; `None` when that is
    /// no host, or the text holds more than a host.
    pub fn parse(text: &str) -> Option<Self> {
        if text.is_empty() {
            return None;
        }
        let web = Url::parse(&format!("http://{text}/")).ok()?;
        let has_user = !web.username().is_empty() || web.password().is_some();
        let is_bare = web.port().is_none() && web[url::Position::BeforePath..] == *"/";
        if has_user || !is_bare {
            return None;
        }
        match web.host()? {
            url::Host::Domain(name) => domain(name),
            url::Host::Ipv4(address) => Some(Self {
                text: address.to_string(),
                kind: HostKind::Ipv4,
            }),
            ipv6 @ url::Host::Ipv6(_) => Some(Self {
                text: ipv6.to_string(),
                kind: HostKind::Ipv6,
            }),
        }
    }

    pub fn as_str(&self) -> &str {
        &self.text
    }

    pub fn kind(&self) -> HostKind {
        self.kind
    }
}

fn domain(name: &str) -> Option<Host> {
    let bare = name.strip_suffix('.').unwrap_or(name);
    if bare.split('.').any(str::is_empty) {
        return None;
    }
    Some(Host {
        text: bare.to_owned(),
        kind: HostKind::Domain,
    })
}

impl fmt::Display for Host {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.text)
    }
}
