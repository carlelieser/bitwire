//! The integration tests: one test binary for the crate, one module per
//! file (CONTRIBUTING.md, "Tests").
//!
//! Each test installs the process's panic hook. cargo-nextest runs every
//! test in a process of its own, so no two tests share one.

mod channel;
mod fatal;
mod hook;
mod location;
mod saved;
mod support;
mod symbols;
