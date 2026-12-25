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

/// The settings file's name in the config folder.
pub const CONFIG_FILE: &str = "config.toml";
/// The database's name in the data folder.
pub const DATABASE: &str = "bitwire.db";
/// The lock's name in the data folder.
pub const LOCK: &str = "engine.lock";
/// The session token's name in the data folder.
pub const TOKEN: &str = "rpc.token";
/// The capture token's name in the data folder.
pub const CAPTURE_TOKEN: &str = "rpc.capture.token";
/// The endpoint record's name in the data folder.
pub const ENDPOINT_RECORD: &str = "rpc.endpoint";
/// The instance id's name in the data folder.
pub const INSTANCE: &str = "instance.id";

/// The settings file, read once as the engine starts (ARCHITECTURE §12.4).
pub fn config_file(config_dir: &Path) -> PathBuf {
    config_dir.join(CONFIG_FILE)
}

fn folder_name() -> &'static str {
    if cfg!(any(target_os = "macos", windows)) {
        "Bitwire"
    } else {
        "bitwire"
    }
}

pub fn database(data_dir: &Path) -> PathBuf {
    data_dir.join(DATABASE)
}

/// Held exclusively by the running engine, so a second one refuses to start.
pub fn lock(data_dir: &Path) -> PathBuf {
    data_dir.join(LOCK)
}

/// The session token, owner-only, rotated on every engine start.
pub fn token(data_dir: &Path) -> PathBuf {
    data_dir.join(TOKEN)
}

/// The data folder's instance id, owner-only, written once.
pub fn instance(data_dir: &Path) -> PathBuf {
    data_dir.join(INSTANCE)
}

/// The capture token, owner-only, rotated with the session token: it
/// allows the `capture` scope and nothing more (ARCHITECTURE §9.1).
pub fn capture_token(data_dir: &Path) -> PathBuf {
    data_dir.join(CAPTURE_TOKEN)
}

/// Where the running engine wrote the endpoint it listens on, so a client
/// whose environment differs from the engine's finds it (ARCHITECTURE §8.2).
pub fn endpoint_record(data_dir: &Path) -> PathBuf {
    data_dir.join(ENDPOINT_RECORD)
}

/// Where local clients connect.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Endpoint {
    /// A Unix domain socket (macOS, Linux, FreeBSD).
    Socket(PathBuf),
    /// A Windows named pipe, such as `\\.\pipe\bitwire-…`.
    Pipe(String),
}

impl Endpoint {
    /// The endpoint as [`endpoint_record`] holds it: `socket <path>` or
    /// `pipe <name>`; none for a socket path that is not UTF-8.
    pub fn record(&self) -> Option<String> {
        match self {
            Self::Socket(path) => Some(format!("{SOCKET}{}", path.to_str()?)),
            Self::Pipe(name) => Some(format!("{PIPE}{name}")),
        }
    }

    /// The endpoint a record names; none when the text is not one.
    pub fn from_record(text: &str) -> Option<Self> {
        let line = text.trim_end_matches(['\r', '\n']);
        if let Some(path) = line.strip_prefix(SOCKET).filter(|path| !path.is_empty()) {
            return Some(Self::Socket(PathBuf::from(path)));
        }
        let name = line.strip_prefix(PIPE).filter(|name| !name.is_empty())?;
        Some(Self::Pipe(name.to_owned()))
    }
}

const SOCKET: &str = "socket ";
const PIPE: &str = "pipe ";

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
        Some(runtime_dir) => runtime_socket(data_dir, runtime_dir),
        None => Endpoint::Socket(data_dir.join("rpc.sock")),
    }
}

/// The socket of the engine of `data_dir` in `runtime_dir`, which
/// [`endpoint`] gives where a runtime folder is used: one per data folder,
/// named by a hash of its path.
pub fn runtime_socket(data_dir: &Path, runtime_dir: &Path) -> Endpoint {
    let name = format!("rpc-{:016x}.sock", fnv1a(&data_dir.to_string_lossy()));
    Endpoint::Socket(runtime_dir.join("bitwire").join(name))
}

/// A hash that is the same in every build, unlike `DefaultHasher`.
fn fnv1a(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}
