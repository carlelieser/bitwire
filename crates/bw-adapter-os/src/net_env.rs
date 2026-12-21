//! `NetEnvPort` from the system's routing table, without sending a packet.

use std::io::{self, ErrorKind};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, UdpSocket};

use bw_core::ports::NetEnvPort;

/// Addresses reserved for documentation (RFC 5737, RFC 3849): no host
/// answers there, so only the machine's own routes decide the result.
const IPV4_TARGET: IpAddr = IpAddr::V4(Ipv4Addr::new(192, 0, 2, 1));
const IPV6_TARGET: IpAddr = IpAddr::V6(Ipv6Addr::new(0x2001, 0xdb8, 0, 0, 0, 0, 0, 1));

/// What the system says when asked to route to an address.
pub trait Routes: Send + Sync {
    /// `Ok` when a route exists; an error says why none was found.
    fn route_to(&self, target: IpAddr) -> io::Result<()>;
}

/// Asks the operating system. Connecting a UDP socket only picks a route,
/// so nothing is sent.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemRoutes;

impl Routes for SystemRoutes {
    fn route_to(&self, target: IpAddr) -> io::Result<()> {
        let local = match target {
            IpAddr::V4(_) => SocketAddr::from((Ipv4Addr::UNSPECIFIED, 0)),
            IpAddr::V6(_) => SocketAddr::from((Ipv6Addr::UNSPECIFIED, 0)),
        };
        UdpSocket::bind(local)?.connect(SocketAddr::new(target, 9))
    }
}

/// Online unless the system has no route to the internet over IPv4 and over
/// IPv6. Only an answer that names a missing route counts as one; any other
/// error leaves the machine online, so a failure that is not about routing
/// never waives a retry.
#[derive(Clone, Copy, Debug)]
pub struct OsNetEnv<R = SystemRoutes> {
    routes: R,
}

impl OsNetEnv {
    /// Asks the operating system.
    pub fn new() -> Self {
        Self::over(SystemRoutes)
    }
}

impl Default for OsNetEnv {
    fn default() -> Self {
        Self::new()
    }
}

impl<R: Routes> OsNetEnv<R> {
    /// Decides from what `routes` answers, such as a fake that has none.
    pub fn over(routes: R) -> Self {
        Self { routes }
    }
}

impl<R: Routes> NetEnvPort for OsNetEnv<R> {
    fn is_online(&self) -> bool {
        [IPV4_TARGET, IPV6_TARGET]
            .into_iter()
            .any(|target| !is_missing(&self.routes.route_to(target)))
    }
}

/// Whether `answer` says there is no route.
fn is_missing(answer: &io::Result<()>) -> bool {
    matches!(
        answer.as_ref().err().map(io::Error::kind),
        Some(ErrorKind::NetworkUnreachable | ErrorKind::HostUnreachable | ErrorKind::AddrNotAvailable)
    )
}
