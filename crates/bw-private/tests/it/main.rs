//! The integration tests: one test binary for the crate, one module per
//! file (CONTRIBUTING.md, "Tests").

mod entries;
#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;
