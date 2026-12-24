//! Fake ports, fault-injecting HTTP server, and port contract tests
//! (ARCHITECTURE §14).
//!
//! - [`fakes`]: in-memory adapters for every v0.1 port.
//! - [`bench`]: measurement helpers for `cargo xtask bench`.
//! - [`contract`]: one suite per port; every adapter of a port must pass it.
//! - [`executable`]: programs a test writes and then runs.
//! - [`fuzz`]: fuzz target bodies for cargo-fuzz and the smoke test.
//! - [`fuzz_smoke`]: runs fuzz targets on seeds and mutations on stable Rust.
//! - [`plugin_fixture`]: the plugin host's fixture plugin, built for tests.
//! - [`server`]: an HTTP server that drops, stalls, corrupts, and lies on cue.
//! - [`torrent`]: `.torrent` files built from file contents, and fuzz
//!   targets for the core's torrent parsers.

// The one library that may print: it runs only in tests and benchmarks,
// whose output a person reads.
#![allow(clippy::print_stdout, clippy::print_stderr, clippy::dbg_macro)]

pub mod bench;
pub mod contract;
pub mod executable;
pub mod fakes;
pub mod fuzz;
pub mod fuzz_smoke;
pub mod plugin_fixture;
pub mod server;
pub mod torrent;
