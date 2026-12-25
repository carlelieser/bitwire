//! The engine, the desktop shell and the CLI all decide here, so they agree.

use std::fmt;
use std::path::{Path, PathBuf};

use crate::paths::{self, Endpoint};

#[derive(Clone, Default, PartialEq, Eq)]
pub struct Surroundings {
    pub moved: Option<PathBuf>,
    pub data_base: Option<PathBuf>,
    pub config_base: Option<PathBuf>,
    pub runtime_dir: Option<PathBuf>,
    pub config_dir: Option<PathBuf>,
    /// Tests set it to start an engine listening elsewhere.
    pub listening: Option<Endpoint>,
}

/// Only [`locate`] makes one, so the engine's roots are always these folders.
#[derive(Clone, PartialEq, Eq)]
pub struct Location {
    data: PathBuf,
    config: PathBuf,
    endpoint: Endpoint,
}

impl Location {
    pub fn data(&self) -> &Path {
        &self.data
    }

    pub fn config(&self) -> &Path {
        &self.config
    }

    pub fn endpoint(&self) -> &Endpoint {
        &self.endpoint
    }
}

/// Never names folders or the endpoint, which can name the account.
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

/// Names no folder, as folders and endpoint names can name the account.
impl fmt::Debug for Location {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Location(..)")
    }
}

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
