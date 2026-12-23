//! The `bitwire:plugin` WIT package the host implements; its files are
//! `wit/` at the repository root (PLUGINS §6).

/// The WIT package name.
pub const PACKAGE: &str = "bitwire:plugin";
/// The package version this host implements, which a manifest's `api` must
/// equal: release candidates are not compatible with each other (PLUGINS §10).
pub const API_VERSION: &str = "1.0.0-rc.1";
/// The WASI 0.2 release whose interfaces `wit/deps/` vendors.
pub const WASI_VERSION: &str = "0.2.12";
/// The interfaces of PLUGINS §6 that this release leaves out, with the
/// worlds that export them and the imports of them (PLUGINS §10). An
/// extension kind of the same name is not a kind of this release.
pub const DEFERRED_INTERFACES: [&str; 3] = ["protocol", "verifier", "tls"];
