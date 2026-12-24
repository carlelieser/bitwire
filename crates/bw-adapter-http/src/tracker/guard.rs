//! Which addresses a tracker may be reached at: public ones only
//! (`bw_core::special_addresses`), checked on every lookup, redirect, and connection, so
//! a name that later resolves to this computer or its network (DNS
//! rebinding) is still refused. Lookups run a few at a time.

use std::fmt;
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;

use bw_core::net::is_blocked_port;
use bw_core::special_addresses::is_globally_reachable;
use bw_core::torrent::announce::{TrackerError, TrackerErrorKind};
use tokio::sync::Semaphore;
use url::{Host, Url};

use super::network::{LookupPermit, TrackerNetwork};
use super::unreachable;

/// Name lookups trackers may have running at once, for every torrent
/// together, so slow DNS for many trackers cannot take the blocking pool
/// file I/O also runs on; the engine shares announces out among torrents.
const MAX_LOOKUPS: usize = 4;

/// The network trackers are reached over, and the lookups it may run.
#[derive(Clone)]
pub(super) struct Guard {
    network: Arc<dyn TrackerNetwork>,
    lookups: Arc<Semaphore>,
}

/// Why no connection to a tracker was made.
#[derive(Debug)]
pub(super) enum Unreached {
    Lookup,
    NotPublic,
    Connect,
}

impl Guard {
    pub(super) fn new(network: Arc<dyn TrackerNetwork>) -> Self {
        Self {
            network,
            lookups: Arc::new(Semaphore::new(MAX_LOOKUPS)),
        }
    }

    pub(super) fn network(&self) -> &dyn TrackerNetwork {
        self.network.as_ref()
    }

    /// The public addresses of `host`, an address or a name; none is an error.
    pub(super) async fn addresses(&self, host: &str, port: u16) -> Result<Vec<SocketAddr>, Unreached> {
        let found = match host.parse::<IpAddr>() {
            Ok(address) => vec![SocketAddr::new(address, port)],
            Err(_) => {
                let slot = Arc::clone(&self.lookups).acquire_owned().await;
                let permit = LookupPermit::new(slot.map_err(|_| Unreached::Lookup)?);
                let found = self.network.lookup(host, port, permit).await;
                found.map_err(|_| Unreached::Lookup)?
            }
        };
        let kept: Vec<SocketAddr> = found
            .into_iter()
            .filter(|address| is_globally_reachable(address.ip()))
            .collect();
        if kept.is_empty() {
            return Err(Unreached::NotPublic);
        }
        Ok(kept)
    }
}

/// Refuses `url` when it holds a user name or password, which no sign-in
/// goes with, its port is another service's, or its host is an address
/// that is not public; a name is checked when it is looked up.
pub(super) fn check(url: &Url) -> Result<(), TrackerError> {
    if !url.username().is_empty() || url.password().is_some() {
        return Err(TrackerError::new(
            TrackerErrorKind::Unsupported,
            "a tracker URL may not hold a user name or password",
        ));
    }
    if let Some(port) = url.port_or_known_default().filter(|port| is_blocked_port(*port)) {
        return Err(TrackerError::new(
            TrackerErrorKind::Unsupported,
            format!("port {port} is used by another service"),
        ));
    }
    let address = match url.host() {
        Some(Host::Ipv4(v4)) => IpAddr::V4(v4),
        Some(Host::Ipv6(v6)) => IpAddr::V6(v6),
        _ => return Ok(()),
    };
    if is_globally_reachable(address) {
        return Ok(());
    }
    Err(not_public())
}

fn not_public() -> TrackerError {
    TrackerError::new(
        TrackerErrorKind::NotPublic,
        "the tracker is on this computer or its network",
    )
}

impl From<&Unreached> for TrackerError {
    fn from(reason: &Unreached) -> Self {
        match reason {
            Unreached::Lookup => unreachable("the tracker's name did not resolve"),
            Unreached::NotPublic => not_public(),
            Unreached::Connect => unreachable("the tracker could not be reached"),
        }
    }
}

impl fmt::Display for Unreached {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Lookup => "the name did not resolve",
            Self::NotPublic => "every address is on this computer or its network",
            Self::Connect => "no address could be connected to",
        })
    }
}

impl std::error::Error for Unreached {}
