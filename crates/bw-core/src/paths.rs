use std::path::{Path, PathBuf};

pub fn data_dir(base: &Path) -> PathBuf {
    base.join(folder_name())
}

pub fn config_dir(base: &Path) -> PathBuf {
    base.join(folder_name())
}

pub const CONFIG_FILE: &str = "config.toml";
pub const DATABASE: &str = "bitwire.db";
pub const LOCK: &str = "engine.lock";
pub const TOKEN: &str = "rpc.token";
pub const CAPTURE_TOKEN: &str = "rpc.capture.token";
pub const ENDPOINT_RECORD: &str = "rpc.endpoint";
pub const INSTANCE: &str = "instance.id";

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

pub fn lock(data_dir: &Path) -> PathBuf {
    data_dir.join(LOCK)
}

pub fn token(data_dir: &Path) -> PathBuf {
    data_dir.join(TOKEN)
}

pub fn instance(data_dir: &Path) -> PathBuf {
    data_dir.join(INSTANCE)
}

/// It allows the `capture` scope and nothing more.
pub fn capture_token(data_dir: &Path) -> PathBuf {
    data_dir.join(CAPTURE_TOKEN)
}

pub fn endpoint_record(data_dir: &Path) -> PathBuf {
    data_dir.join(ENDPOINT_RECORD)
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Endpoint {
    Socket(PathBuf),
    Pipe(String),
}

impl Endpoint {
    pub fn record(&self) -> Option<String> {
        match self {
            Self::Socket(path) => Some(format!("{SOCKET}{}", path.to_str()?)),
            Self::Pipe(name) => Some(format!("{PIPE}{name}")),
        }
    }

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

/// Named after a hash of the data folder, so engines with different data
/// folders never take over each other's endpoint.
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
