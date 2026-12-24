//! Which peers a tracker or a magnet link may make the engine dial: only
//! hosts on the public internet (`crate::special_addresses`, the one
//! table), off the ports of other services, since every tracker a torrent
//! may reach is public (FEATURES F-2.10) and a link is anyone's, and either
//! could otherwise aim the engine at this computer, its network, or a
//! service.

use std::net::SocketAddr;

use crate::net::is_blocked_port;
use crate::special_addresses::is_globally_reachable;

/// The lowest port a named peer may have: the ports below are services'.
pub const MIN_PEER_PORT: u16 = 1024;

/// Whether a peer a tracker or a magnet link named may be dialed: a
/// globally reachable address, at [`MIN_PEER_PORT`] or above, on no
/// blocked port.
pub fn is_peer_address(peer: &SocketAddr) -> bool {
    let is_service_port = peer.port() < MIN_PEER_PORT || is_blocked_port(peer.port());
    !is_service_port && is_globally_reachable(peer.ip())
}
