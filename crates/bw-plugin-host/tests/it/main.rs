//! The integration tests: one test binary for the crate, one module per
//! file (CONTRIBUTING.md, "Tests").

mod fuzz_smoke;
mod host_globs;
mod manifest;
mod manifest_refusals;
mod package;
mod support;
mod wit;
mod wit_spec;
