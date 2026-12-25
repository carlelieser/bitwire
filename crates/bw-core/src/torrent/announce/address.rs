//! Untrusted peer lists could otherwise aim the engine at this computer, its network, or a local
//! service.

use std::net::SocketAddr;

use crate::net::is_blocked_port;
use crate::special_addresses::is_globally_reachable;

/// Ports below this belong to services.
pub const MIN_PEER_PORT: u16 = 1024;

pub fn is_peer_address(peer: &SocketAddr) -> bool {
    let is_service_port = peer.port() < MIN_PEER_PORT || is_blocked_port(peer.port());
    !is_service_port && is_globally_reachable(peer.ip())
}
