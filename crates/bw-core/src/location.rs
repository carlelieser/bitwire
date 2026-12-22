//! Where the engine of this user lives (ARCHITECTURE §8.2): its data and
//! config folders and its endpoint, decided from what the caller read of
//! the process's surroundings. The engine, the desktop shell, and the CLI
//! all decide here, so for one environment they agree.

use std::path::{Path, PathBuf};

use crate::paths::{self, Endpoint};

/// What a process read of its surroundings; each is absent when not set.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Surroundings {
    /// `BITWIRE_DATA_DIR`: the data and config folders, both in it.
    pub moved: Option<PathBuf>,
    /// The running program's folder, when a `portable.flag` is in it (F-7.2).
    pub portable: Option<PathBuf>,
    /// The platform's per-user data folder (`dirs::data_local_dir`).
    pub data_base: Option<PathBuf>,
    /// The platform's per-user config folder (`dirs::config_dir`).
    pub config_base: Option<PathBuf>,
    /// `$XDG_RUNTIME_DIR`.
    pub runtime_dir: Option<PathBuf>,
}

/// An engine's folders and where it listens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Location {
    pub data: PathBuf,
    /// Where `config.toml` is read from.
    pub config: PathBuf,
    pub endpoint: Endpoint,
}

/// Where the engine lives, first match wins: `explicit` (a `--data-dir`
/// flag), portable mode on Windows and Linux, `BITWIRE_DATA_DIR`, then the
/// platform's per-user folders. None when nothing gives a folder.
pub fn locate(surroundings: &Surroundings, explicit: Option<&Path>) -> Option<Location> {
    let portable = surroundings
        .portable
        .as_ref()
        .filter(|_| cfg!(any(windows, target_os = "linux")))
        .map(|dir| dir.join("data"));
    let in_one = explicit
        .map(Path::to_path_buf)
        .or(portable)
        .or_else(|| surroundings.moved.clone());
    let (data, config) = match in_one {
        Some(dir) => (dir.clone(), dir),
        None => (
            paths::data_dir(surroundings.data_base.as_deref()?),
            paths::config_dir(surroundings.config_base.as_deref()?),
        ),
    };
    let endpoint = paths::endpoint(&data, surroundings.runtime_dir.as_deref());
    Some(Location {
        data,
        config,
        endpoint,
    })
}

#[cfg(test)]
mod tests;
