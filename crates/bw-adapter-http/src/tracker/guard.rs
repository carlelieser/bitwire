//! Which addresses a tracker may be reached at.

use std::net::{IpAddr, SocketAddr};

use bw_core::torrent::announce::{TrackerError, TrackerErrorKind, is_public_address};
use url::{Host, Url};

/// Where trackers may be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    /// The public internet only, as for every torrent.
    Public,
    /// Anywhere, this computer included: only for tests of this adapter,
    /// which serve their trackers on loopback.
    Anywhere,
}

impl Reach {
    fn allows(self, address: IpAddr) -> bool {
        self == Self::Anywhere || is_public_address(address)
    }

    /// The addresses in `found` that `self` allows; `None` when none is.
    pub(crate) fn allowed(self, found: Vec<SocketAddr>) -> Option<std::vec::IntoIter<SocketAddr>> {
        let kept: Vec<SocketAddr> = found
            .into_iter()
            .filter(|address| self.allows(address.ip()))
            .collect();
        (!kept.is_empty()).then(|| kept.into_iter())
    }

    /// Refuses `url` when its host is an address `self` does not allow; a
    /// name is checked when it resolves.
    pub(crate) fn check_literal(self, url: &Url) -> Result<(), TrackerError> {
        let address = match url.host() {
            Some(Host::Ipv4(v4)) => IpAddr::V4(v4),
            Some(Host::Ipv6(v6)) => IpAddr::V6(v6),
            _ => return Ok(()),
        };
        if self.allows(address) {
            return Ok(());
        }
        Err(not_public())
    }
}

pub(crate) fn not_public() -> TrackerError {
    TrackerError::new(
        TrackerErrorKind::NotPublic,
        "the tracker is on this computer or its network",
    )
}
