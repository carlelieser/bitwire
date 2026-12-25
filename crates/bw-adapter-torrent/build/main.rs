//! Never downloads: the sources come from `cargo xtask vendor-torrent`, and
//! are compiled only when their trees are the pinned ones.

// A build script tells cargo what to do on its standard output.
#![allow(clippy::print_stdout)]

#[cfg(feature = "libtorrent")]
mod compile;
#[cfg(feature = "libtorrent")]
mod pins;
#[cfg(feature = "libtorrent")]
#[path = "../../../xtask/src/vendor/tree.rs"]
mod tree;

fn main() {
    println!("cargo::rerun-if-changed=build");
    #[cfg(feature = "libtorrent")]
    compile::run();
}
