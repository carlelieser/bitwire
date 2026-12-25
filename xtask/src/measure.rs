//! `xtask bench <scenario>`'s parts (bench/README.md).

pub mod binaries;
#[cfg(unix)]
pub mod engine;
#[cfg(unix)]
pub mod folder;
#[cfg(unix)]
pub mod follow;
#[cfg(unix)]
pub mod rpc;
pub mod sampler;
#[cfg(unix)]
pub mod server;
pub mod verdict;

/// Unchecked for that one host, as every result line says. A `--set` list
/// is comma-separated text (ARCHITECTURE §12.4).
pub const TLS_SETTING: &str = "tls.insecure_hosts=127.0.0.1";
