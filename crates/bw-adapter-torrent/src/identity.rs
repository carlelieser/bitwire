//! The peer-id prefix and the version come from `bw_core::client`, which
//! the core's tracker client reads too.

use bw_core::client::client_version;

pub use bw_core::client::client_prefix;

pub fn client_name() -> String {
    format!("Bitwire {}", client_version())
}

pub fn user_agent() -> String {
    format!("Bitwire/{}", client_version())
}
