//! Where an engine keeps its files (ARCHITECTURE §8.2). Pure: callers pass
//! in the platform base folders they looked up.

use std::path::{Path, PathBuf};

/// The engine's folder under the platform's per-user data folder
/// (`dirs::data_local_dir`): `Bitwire` on macOS and Windows, `bitwire` elsewhere.
pub fn data_dir(base: &Path) -> PathBuf {
    base.join(folder_name())
}

/// The engine's folder under the platform's per-user config folder
/// (`dirs::config_dir`), named as [`data_dir`] is.
pub fn config_dir(base: &Path) -> PathBuf {
    base.join(folder_name())
}

/// The settings file, read once as the engine starts (ARCHITECTURE §12.4).
pub fn config_file(config_dir: &Path) -> PathBuf {
    config_dir.join("config.toml")
}

fn folder_name() -> &'static str {
    if cfg!(any(target_os = "macos", windows)) {
        "Bitwire"
    } else {
        "bitwire"
    }
}

pub fn database(data_dir: &Path) -> PathBuf {
    data_dir.join("bitwire.db")
}

/// Held exclusively by the running engine, so a second one refuses to start.
pub fn lock(data_dir: &Path) -> PathBuf {
    data_dir.join("engine.lock")
}

/// The session token, owner-only, rotated on every engine start.
pub fn token(data_dir: &Path) -> PathBuf {
    data_dir.join("rpc.token")
}

/// Where local clients connect.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Endpoint {
    /// A Unix domain socket (macOS, Linux, FreeBSD).
    Socket(PathBuf),
    /// A Windows named pipe, such as `\\.\pipe\bitwire-…`.
    Pipe(String),
}

/// The local RPC endpoint for an engine using `data_dir`. `runtime_dir` is
/// `$XDG_RUNTIME_DIR` where it is set; it is used on Linux and FreeBSD.
///
/// Endpoints outside the data folder are named after a hash of it, so
/// engines with different data folders (portable installs, `--data-dir`,
/// tests) never take over each other's endpoint.
pub fn endpoint(data_dir: &Path, runtime_dir: Option<&Path>) -> Endpoint {
    if cfg!(windows) {
        // Windows paths are case-insensitive: one folder, one pipe.
        let folder = data_dir.to_string_lossy().to_lowercase();
        return Endpoint::Pipe(format!(r"\\.\pipe\bitwire-{:016x}", fnv1a(&folder)));
    }
    let uses_runtime_dir = cfg!(not(target_os = "macos"));
    match runtime_dir.filter(|_| uses_runtime_dir) {
        Some(runtime_dir) => {
            let name = format!("rpc-{:016x}.sock", fnv1a(&data_dir.to_string_lossy()));
            Endpoint::Socket(runtime_dir.join("bitwire").join(name))
        }
        None => Endpoint::Socket(data_dir.join("rpc.sock")),
    }
}

/// A hash that is the same in every build, unlike `DefaultHasher`.
fn fnv1a(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}
