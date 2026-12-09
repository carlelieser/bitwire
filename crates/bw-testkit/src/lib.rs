//! Fake ports, fault-injecting HTTP server, and port contract tests
//! (ARCHITECTURE §14).
//!
//! - [`fakes`]: in-memory adapters for every v0.1 port.
//! - [`contract`]: one suite per port; every adapter of a port must pass it.
//! - [`server`]: an HTTP server that drops, stalls, corrupts, and lies on cue.

pub mod contract;
pub mod fakes;
pub mod server;
