//! The integration tests: one test binary for the crate, one module per
//! file (CONTRIBUTING.md, "Tests"). Modules that drive libtorrent build only
//! with the `libtorrent` feature.

#[cfg(feature = "libtorrent")]
mod adding;
#[cfg(feature = "libtorrent")]
mod addresses;
#[cfg(feature = "libtorrent")]
mod alerts;
#[cfg(feature = "libtorrent")]
mod build;
mod disk;
mod identity;
#[cfg(feature = "libtorrent")]
mod magnet;
#[cfg(feature = "libtorrent")]
mod rates;
#[cfg(feature = "libtorrent")]
mod session;
#[cfg(feature = "libtorrent")]
mod shutdown;
mod support;
mod torrent_file;
