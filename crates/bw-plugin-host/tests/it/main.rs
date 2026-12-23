//! The integration tests: one test binary for the crate, one module per
//! file (CONTRIBUTING.md, "Tests").

mod broker;
mod fuzz_smoke;
mod lifecycle;
mod lifecycle_changes;
mod logs;
mod manifest;
mod manifest_refusals;
mod package;
mod sandbox;
mod support;
mod wit;
