//! What Bitwire calls itself to peers (FEATURES F-2.10 "Peer identity").
//! The peer-id prefix and the version come from `bw_core::client`, which
//! the core's tracker client reads too (A-55).

use bw_core::client::client_version;

pub use bw_core::client::client_prefix;

/// The client name of the extension handshake, as `Bitwire 0.1.0-dev`.
pub fn client_name() -> String {
    format!("Bitwire {}", client_version())
}

/// The `User-Agent` of HTTP requests libtorrent would make.
pub fn user_agent() -> String {
    format!("Bitwire/{}", client_version())
}
