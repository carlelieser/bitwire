//! Which addresses a torrent may make the engine reach. Its trackers must
//! be on the public internet, so a torrent cannot reach a router, a printer,
//! or this computer's own services (this engine's RPC among them); its
//! peers may be on the local network, where other clients often are, but
//! never on this computer or at an address that is not one host's.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

/// Whether a tracker at `address` may be announced to: not loopback,
/// private, shared (CGNAT), link-local, unspecified, broadcast, multicast,
/// documentation, benchmarking, or reserved, in IPv4 or IPv6; an IPv4
/// address mapped into IPv6 or carried by 6to4 is judged as itself.
pub fn is_public_address(address: IpAddr) -> bool {
    match canonical(address) {
        IpAddr::V4(v4) => is_public_v4(v4),
        IpAddr::V6(v6) => is_public_v6(v6),
    }
}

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

fn is_public_v4(address: Ipv4Addr) -> bool {
    let [a, b, c, _] = address.octets();
    let is_special = any([
        address.is_private(),
        address.is_loopback(),
        address.is_link_local(),
        address.is_broadcast(),
        address.is_multicast(),
        address.is_documentation(),
    ]);
    let is_reserved = any([
        a == 0,
        a >= 240,
        a == 100 && (64..128).contains(&b),
        a == 192 && b == 0 && c == 0,
        a == 198 && (b == 18 || b == 19),
    ]);
    !is_special && !is_reserved
}

fn is_public_v6(address: Ipv6Addr) -> bool {
    let [first, second, third, ..] = address.segments();
    // 6to4 (2002::/16) carries an IPv4 address, judged as itself.
    if first == 0x2002 {
        let [a, b] = second.to_be_bytes();
        let [c, d] = third.to_be_bytes();
        return is_public_v4(Ipv4Addr::new(a, b, c, d));
    }
    let is_special = any([
        address.is_loopback(),
        address.is_unspecified(),
        address.is_multicast(),
        address.is_unique_local(),
        address.is_unicast_link_local(),
    ]);
    let is_documentation = first == 0x2001 && second == 0x0db8;
    // Only 2000::/3 is handed out as global unicast.
    let is_unrouted = first & 0xe000 != 0x2000;
    !is_special && !is_documentation && !is_unrouted
}
