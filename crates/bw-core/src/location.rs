//! Where the engine of this user lives (ARCHITECTURE §8.2): its data and
//! config folders and its endpoint, decided from what the caller read of
//! the process's surroundings. The engine, the desktop shell, and the CLI
//! all decide here, so for one environment they agree.

use std::fmt;
use std::path::{Path, PathBuf};

use crate::paths::{self, Endpoint};

/// What a process read of its surroundings; each is absent when not set.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Surroundings {
    /// `BITWIRE_DATA_DIR`: the data and config folders, both in it.
    pub moved: Option<PathBuf>,
    /// The platform's per-user data folder (`dirs::data_local_dir`).
    pub data_base: Option<PathBuf>,
    /// The platform's per-user config folder (`dirs::config_dir`).
    pub config_base: Option<PathBuf>,
    /// `$XDG_RUNTIME_DIR`.
    pub runtime_dir: Option<PathBuf>,
    /// A `--config-dir` flag: where `config.toml` is read from, over the
    /// rest.
    pub config_dir: Option<PathBuf>,
    /// Where the caller has the engine listen, over the endpoint its data
    /// folder gives; tests set it to start an engine listening elsewhere.
    pub listening: Option<Endpoint>,
}

/// An engine's folders and where it listens. Only [`locate`] makes one,
/// from the folder settings, so the engine's roots (`own_path::Roots`)
/// are always these folders: whatever is passed as the data or config
/// folder is an own folder, by definition (A-150).
#[derive(Clone, PartialEq, Eq)]
pub struct Location {
    data: PathBuf,
    /// Where `config.toml` is read from.
    config: PathBuf,
    endpoint: Endpoint,
}

impl Location {
    /// The data folder.
    pub fn data(&self) -> &Path {
        &self.data
    }

    /// Where `config.toml` is read from.
    pub fn config(&self) -> &Path {
        &self.config
    }

    pub fn endpoint(&self) -> &Endpoint {
        &self.endpoint
    }
}

/// Names which settings are set, never their folders or endpoint, which
/// can name the account.
impl fmt::Debug for Surroundings {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Surroundings")
            .field("moved", &self.moved.is_some())
            .field("data_base", &self.data_base.is_some())
            .field("config_base", &self.config_base.is_some())
            .field("runtime_dir", &self.runtime_dir.is_some())
            .field("config_dir", &self.config_dir.is_some())
            .field("listening", &self.listening.is_some())
            .finish()
    }
}

/// Names no folder: the folders can name the account, and a pipe's or a
/// runtime socket's name is a hash of the data folder's path. `Roots`
/// writes them as the log does.
impl fmt::Debug for Location {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Location(..)")
    }
}

/// Where the engine lives, first match wins: `explicit` (a `--data-dir`
/// flag), `BITWIRE_DATA_DIR`, then the platform's per-user folders; the
/// config folder and endpoint the surroundings name win over those. None
/// when nothing gives a folder.
pub fn locate(surroundings: &Surroundings, explicit: Option<&Path>) -> Option<Location> {
    let in_one = explicit
        .map(Path::to_path_buf)
        .or_else(|| surroundings.moved.clone());
    let (data, config) = match in_one {
        Some(dir) => (dir.clone(), dir),
        None => (
            paths::data_dir(surroundings.data_base.as_deref()?),
            paths::config_dir(surroundings.config_base.as_deref()?),
        ),
    };
    let config = surroundings.config_dir.clone().unwrap_or(config);
    let endpoint = surroundings
        .listening
        .clone()
        .unwrap_or_else(|| paths::endpoint(&data, surroundings.runtime_dir.as_deref()));
    Some(Location {
        data,
        config,
        endpoint,
    })
}

#[cfg(test)]
mod tests;
