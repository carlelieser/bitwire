//! The WIT files are `wit/` at the repository root.

pub const PACKAGE: &str = "bitwire:plugin";
/// A manifest's `api` must equal it: release candidates are not compatible
/// with each other.
pub const API_VERSION: &str = "1.0.0-rc.1";
pub const WASI_VERSION: &str = "0.2.12";
/// An extension kind of the same name is not a kind of this release.
pub const DEFERRED_INTERFACES: [&str; 3] = ["protocol", "verifier", "tls"];
