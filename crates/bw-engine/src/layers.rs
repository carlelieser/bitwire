//! Reads the `config.toml` and `BITWIRE_*` settings layers
//! (ARCHITECTURE §12.4); the application checks and merges them.

use std::ffi::OsString;
use std::io;
use std::path::Path;

use bw_adapter_os::{OsPolicy, TomlPolicy};
use bw_app::{ConfigFile, Layers};
use bw_core::ports::{ManagedPolicy, PolicyPort};
use bw_core::{dotted, paths};

use crate::{EngineConfig, PolicyLocation, StartError};

const PREFIX: &str = "BITWIRE_";

pub fn read(config: &EngineConfig) -> Result<Layers, StartError> {
    Ok(Layers {
        file: read_file(&paths::config_file(&config.config_dir))?,
        environment: environment(),
        flags: config.settings_flags.clone(),
        policy: read_policy(&config.policy)?,
    })
}

/// No policy is no layer; one that exists and cannot be read refuses the
/// start, since running without it would lift what it locks.
fn read_policy(location: &PolicyLocation) -> Result<Option<ManagedPolicy>, StartError> {
    let read = match location {
        PolicyLocation::Unmanaged => return Ok(None),
        PolicyLocation::System => OsPolicy::system().read(),
        PolicyLocation::File(path) => TomlPolicy::new(path.clone()).read(),
    };
    read.map_err(|error| StartError::Settings(error.to_string()))
}

/// No file is no layer; a file that is not TOML refuses the start.
fn read_file(path: &Path) -> Result<Option<ConfigFile>, StartError> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(source) => {
            return Err(StartError::Io {
                action: "read",
                path: path.to_owned(),
                source,
            });
        }
    };
    let table = text
        .parse::<toml::Table>()
        .map_err(|error| StartError::Settings(format!("{}: {error}", path.display())))?;
    let json = serde_json::to_value(table).expect("a TOML table converts to JSON");
    Ok(Some(ConfigFile {
        path: path.to_owned(),
        values: dotted::flatten(json),
    }))
}

fn environment() -> Vec<(String, OsString)> {
    std::env::vars_os()
        .filter_map(|(name, value)| {
            let name = name.into_string().ok()?;
            name.starts_with(PREFIX).then_some((name, value))
        })
        .collect()
}
