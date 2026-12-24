//! The only place libtorrent is reached from Rust. Every function behind it
//! is in `cpp/`, catches every C++ exception, and hands back Rust or plain
//! types; no libtorrent type crosses.

// The bridge's generated glue is `unsafe` by nature; what each call may do
// is stated with it in `cpp/bridge.h`.
#![allow(unsafe_code)]

pub use bridge::*;

#[cxx::bridge(namespace = "bitwire")]
mod bridge {
    unsafe extern "C++" {
        include!("bw-adapter-torrent/cpp/bridge.h");

        /// libtorrent's own version string. Any thread; never blocks.
        fn libtorrent_version() -> String;
    }
}
