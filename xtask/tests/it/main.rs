//! The integration tests: one test binary for the crate, one module per
//! file (CONTRIBUTING.md, "Tests").

mod bench_criteria;
#[cfg(unix)]
mod bench_rpc;
mod bench_sampler;
mod bridge_symbols;
mod bundled_binaries;
mod check_layers;
mod check_test_time;
mod feed;
mod fuzz_lock;
mod msi;
mod own_paths;
mod release_features;
mod shell_lines;
mod support;
mod vendor_fetch;
mod vendor_torrent;
mod vendor_tree;
mod version;
