pub mod disk;
#[cfg(feature = "libtorrent")]
mod ffi;
#[cfg(feature = "libtorrent")]
mod host;
pub mod identity;
#[cfg(feature = "libtorrent")]
pub mod session;
pub mod torrent_file;

#[cfg(feature = "libtorrent")]
pub fn libtorrent_version() -> String {
    ffi::libtorrent_version()
}
