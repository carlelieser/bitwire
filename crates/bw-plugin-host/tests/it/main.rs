//! The integration tests: one test binary for the crate, one module per
//! file (CONTRIBUTING.md, "Tests").

mod broker;
mod fixture_plugin;
mod fuzz_smoke;
mod host_globs;
mod lifecycle;
mod lifecycle_changes;
mod lifecycle_check;
mod lifecycle_compiling;
mod lifecycle_faults;
mod lifecycle_fixture;
mod lifecycle_guards;
mod logs;
mod manifest;
mod manifest_refusals;
mod package;
mod package_checks;
mod package_code;
mod package_zip;
mod revoke;
mod sandbox;
mod sandbox_guards;
mod sandbox_imports;
mod sandbox_ticker;
mod sandbox_wasi;
mod support;
mod wit;
mod wit_spec;
