//! The integration tests: one test binary for the crate, one module per
//! file (CONTRIBUTING.md, "Tests").

#[cfg(unix)]
mod bench_binaries;
mod bench_criteria;
#[cfg(unix)]
mod bench_engine;
#[cfg(unix)]
mod bench_folder;
#[cfg(unix)]
mod bench_follow;
#[cfg(unix)]
mod bench_rpc;
#[cfg(any(target_os = "macos", target_os = "linux"))]
mod bench_sampler;
#[cfg(unix)]
mod bench_wire;
mod bridge_symbols;
mod bundled_binaries;
mod check_layers;
mod check_test_time;
mod feed;
mod fuzz_lock;
mod fuzzing;
mod msi;
mod own_paths;
mod release_features;
mod sbom;
mod shell_lines;
mod support;
mod vendor_fetch;
mod vendor_torrent;
mod vendor_tree;
mod version;
