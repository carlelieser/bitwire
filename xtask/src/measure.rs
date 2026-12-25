//! `xtask bench <scenario>`'s parts (bench/README.md): reading a process's
//! usage, deciding v0.1's performance criteria, and, on Unix, running a
//! release engine and the bench server and speaking the engine's RPC.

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

/// How the engine takes the bench server's certificate: unchecked for that
/// one host, as every result line says. A `--set` list is comma-separated
/// text (ARCHITECTURE §12.4).
pub const TLS_SETTING: &str = "tls.insecure_hosts=127.0.0.1";
