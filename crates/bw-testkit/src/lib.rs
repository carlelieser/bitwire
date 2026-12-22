//! Fake ports, fault-injecting HTTP server, and port contract tests
//! (ARCHITECTURE §14).
//!
//! - [`fakes`]: in-memory adapters for every v0.1 port.
//! - [`bench`]: measurement helpers for `cargo xtask bench`.
//! - [`contract`]: one suite per port; every adapter of a port must pass it.
//! - [`executable`]: programs a test writes and then runs.
//! - [`fuzz`]: fuzz target bodies for cargo-fuzz and the smoke test.
//! - [`server`]: an HTTP server that drops, stalls, corrupts, and lies on cue.

pub mod bench;
pub mod contract;
pub mod executable;
pub mod fakes;
pub mod fuzz;
pub mod server;
