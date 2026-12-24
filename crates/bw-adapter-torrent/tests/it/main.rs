//! The integration tests: one test binary for the crate, one module per
//! file (CONTRIBUTING.md, "Tests"). Modules that drive libtorrent build only
//! with the `libtorrent` feature.

#[cfg(feature = "libtorrent")]
mod adding;
#[cfg(feature = "libtorrent")]
mod address_filter;
#[cfg(feature = "libtorrent")]
mod addresses;
#[cfg(feature = "libtorrent")]
mod alerts;
#[cfg(feature = "libtorrent")]
mod build;
#[cfg(feature = "libtorrent")]
mod discovery;
mod disk;
#[cfg(feature = "libtorrent")]
mod disk_queue;
mod identity;
#[cfg(feature = "libtorrent")]
mod magnet;
#[cfg(feature = "libtorrent")]
mod rates;
#[cfg(feature = "libtorrent")]
mod session;
#[cfg(feature = "libtorrent")]
mod shutdown;
#[cfg(feature = "libtorrent")]
mod stats;
mod support;
mod torrent_file;
#[cfg(feature = "libtorrent")]
mod trackers;
