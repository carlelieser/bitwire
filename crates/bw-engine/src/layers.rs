//! Reads the `config.toml` and `BITWIRE_*` settings layers
//! (ARCHITECTURE §12.4); the application checks and merges them.

use std::ffi::OsString;
use std::io;
use std::path::Path;

use bw_app::{ConfigFile, Layers};
use bw_core::ports::ManagedPolicy;
use bw_core::{dotted, paths};

use crate::{EngineConfig, StartError};

const PREFIX: &str = "BITWIRE_";

pub fn read(config: &EngineConfig) -> Result<Layers, StartError> {
    Ok(Layers {
        file: read_file(&paths::config_file(&config.config_dir))?,
        environment: settings_variables(config.environment.iter().cloned()),
        flags: config.settings_flags.clone(),
        policy: read_policy(config)?,
    })
}

/// No policy is no layer; one that exists and cannot be read refuses the
/// start, since running without it would lift what it locks.
fn read_policy(config: &EngineConfig) -> Result<Option<ManagedPolicy>, StartError> {
    config
        .policy
        .read()
        .map_err(|error| StartError::Policy(error.to_string()))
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

/// The variables the settings layer reads: those named `BITWIRE_*`.
pub fn settings_variables<N: Into<OsString>>(
    variables: impl IntoIterator<Item = (N, OsString)>,
) -> Vec<(String, OsString)> {
    variables
        .into_iter()
        .filter_map(|(name, value)| Some((name.into().into_string().ok()?, value)))
        .filter(|(name, _)| name.starts_with(PREFIX))
        .collect()
}
