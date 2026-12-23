//! Which peers a tracker or a magnet link may make the engine dial.

use std::net::{IpAddr, SocketAddr};

/// Whether a peer a tracker or a magnet link named may be dialed: a port,
/// and an address of one host that is not this computer.
pub fn is_peer_address(peer: &SocketAddr) -> bool {
    let address = canonical(peer.ip());
    let is_one_host = match address {
        IpAddr::V4(v4) => !any([v4.is_broadcast(), v4.is_multicast(), v4.octets()[0] == 0]),
        IpAddr::V6(v6) => !v6.is_multicast(),
    };
    let is_elsewhere = !any([address.is_loopback(), address.is_unspecified()]);
    peer.port() != 0 && is_one_host && is_elsewhere
}

fn any<const N: usize>(checks: [bool; N]) -> bool {
    checks.contains(&true)
}

fn canonical(address: IpAddr) -> IpAddr {
    match address {
        IpAddr::V6(v6) => v6.to_ipv4_mapped().map_or(address, IpAddr::V4),
        IpAddr::V4(_) => address,
    }
}
