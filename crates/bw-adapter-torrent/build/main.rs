//! Compiles the vendored libtorrent and the C++ bridge, with the
//! `libtorrent` feature only (ADR-0007 addendum). It never downloads: the
//! sources come from `cargo xtask vendor-torrent`, and are compiled only
//! when the sums recorded for them are the pinned ones.

// A build script tells cargo what to do on its standard output.
#![allow(clippy::print_stdout)]

#[cfg(feature = "libtorrent")]
mod compile;
#[cfg(feature = "libtorrent")]
mod pins;

fn main() {
    println!("cargo::rerun-if-changed=build");
    #[cfg(feature = "libtorrent")]
    compile::run();
}
