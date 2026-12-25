use bw_core::plugin::Capability;
use url::Url;

use super::capability::{Hosts, Scope};
use super::host::Host;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Place {
    pub capability: Capability,
    pub host: Host,
    pub port: Option<u16>,
}

impl Place {
    pub fn of_address(capability: Capability, address: &str) -> Option<Self> {
        let url = Url::parse(address).ok()?;
        let host = Host::of_url(&url)?;
        if url.port() == Some(0) {
            return None;
        }
        let port = match capability {
            Capability::Network => None,
            Capability::Sockets => Some(url.port().or_else(|| default_port(url.scheme()))?),
            _ => return None,
        };
        Some(Self {
            capability,
            host,
            port,
        })
    }
}

fn default_port(scheme: &str) -> Option<u16> {
    match scheme {
        "http" | "ws" => Some(80),
        "https" | "wss" => Some(443),
        _ => None,
    }
}

impl Scope {
    /// `network = "*"` reaches every network place, never a socket one.
    pub fn reaches(&self, place: &Place) -> bool {
        match (self, place.capability) {
            (Self::Network { hosts, .. }, Capability::Network) => match hosts {
                Hosts::Any => true,
                Hosts::Listed(globs) => globs.iter().any(|glob| glob.covers(&place.host)),
            },
            (Self::Sockets { hosts, ports }, Capability::Sockets) => {
                let is_port = ports.is_empty() || place.port.is_some_and(|port| ports.contains(&port));
                let is_host = matches!(hosts, Hosts::Listed(globs) if globs.iter().any(|glob| glob.covers(&place.host)));
                is_host && is_port
            }
            _ => false,
        }
    }
}
