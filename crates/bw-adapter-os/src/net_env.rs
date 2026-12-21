//! `NetEnvPort` from the system's routing table, without sending a packet.

use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, UdpSocket};

use bw_core::ports::NetEnvPort;

/// Addresses reserved for documentation (RFC 5737, RFC 3849): no host
/// answers there, so only the machine's own routes decide the result.
const IPV4_TARGET: IpAddr = IpAddr::V4(Ipv4Addr::new(192, 0, 2, 1));
const IPV6_TARGET: IpAddr = IpAddr::V6(Ipv6Addr::new(0x2001, 0xdb8, 0, 0, 0, 0, 0, 1));

/// Online while the system has a route to the internet over IPv4 or IPv6.
#[derive(Clone, Copy, Debug, Default)]
pub struct OsNetEnv;

impl NetEnvPort for OsNetEnv {
    fn is_online(&self) -> bool {
        has_route(IPV4_TARGET) || has_route(IPV6_TARGET)
    }
}

/// Whether the system can route to `target`. Connecting a UDP socket only
/// picks a route, so nothing is sent.
pub fn has_route(target: IpAddr) -> bool {
    let local = match target {
        IpAddr::V4(_) => SocketAddr::from((Ipv4Addr::UNSPECIFIED, 0)),
        IpAddr::V6(_) => SocketAddr::from((Ipv6Addr::UNSPECIFIED, 0)),
    };
    connect(local, SocketAddr::new(target, 9)).is_ok()
}

fn connect(local: SocketAddr, remote: SocketAddr) -> io::Result<()> {
    UdpSocket::bind(local)?.connect(remote)
}
