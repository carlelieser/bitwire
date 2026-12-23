//! Which peers a tracker or a magnet link may make the engine dial: only
//! hosts on the public internet, since every tracker a torrent may reach
//! is public (FEATURES F-2.10) and a link is anyone's, and either could
//! otherwise aim the engine at this computer or its network.

use std::net::SocketAddr;

use crate::net::is_public_address;

/// The lowest port a named peer may have: the ports below are services'.
pub const MIN_PEER_PORT: u16 = 1024;

/// Whether a peer a tracker or a magnet link named may be dialed: a public
/// address, at [`MIN_PEER_PORT`] or above.
pub fn is_peer_address(peer: &SocketAddr) -> bool {
    peer.port() >= MIN_PEER_PORT && is_public_address(peer.ip())
}
