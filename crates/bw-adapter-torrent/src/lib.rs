//! BitTorrent on libtorrent-rasterbar 2.0, through a narrow C++ bridge
//! (ADR-0007). The C++ builds only with the `libtorrent` feature.

pub mod disk;
pub mod identity;
#[cfg(feature = "libtorrent")]
mod ffi;
#[cfg(feature = "libtorrent")]
mod host;
#[cfg(feature = "libtorrent")]
pub mod session;
pub mod torrent_file;

/// The libtorrent release the adapter is built on.
#[cfg(feature = "libtorrent")]
pub fn libtorrent_version() -> String {
    ffi::libtorrent_version()
}
