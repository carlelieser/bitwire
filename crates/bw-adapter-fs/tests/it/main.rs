//! The integration tests: one test binary for the crate, one module per
//! file (CONTRIBUTING.md, "Tests").

mod exfat;
mod finished;
mod folding;
mod links;
mod overwrite;
mod part_store;
mod refusals;
mod space;
mod sparse;
mod storage;
#[cfg(target_os = "macos")]
#[path = "../support/mod.rs"]
mod support;
mod writes;
