//! Reads the `config.toml` and `BITWIRE_*` settings layers
//! (ARCHITECTURE §12.4); the application checks and merges them.

use std::ffi::OsString;
use std::io;
use std::path::Path;

use bw_app::{ConfigFile, Layers};
use bw_core::paths;
use serde_json::{Map, Value};

use crate::{EngineConfig, StartError};

const PREFIX: &str = "BITWIRE_";

pub fn read(config: &EngineConfig) -> Result<Layers, StartError> {
    Ok(Layers {
        file: read_file(&paths::config_file(&config.config_dir))?,
        environment: environment(),
        flags: config.settings_flags.clone(),
    })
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
    let mut values = Map::new();
    flatten("", table, &mut values);
    Ok(Some(ConfigFile {
        path: path.to_owned(),
        values,
    }))
}

/// `[connections] per_job = 8` as `connections.per_job`.
fn flatten(prefix: &str, table: toml::Table, values: &mut Map<String, Value>) {
    for (name, value) in table {
        let key = match prefix {
            "" => name,
            _ => format!("{prefix}.{name}"),
        };
        match value {
            toml::Value::Table(inner) => flatten(&key, inner, values),
            other => {
                let json = serde_json::to_value(other).expect("a TOML value converts to JSON");
                values.insert(key, json);
            }
        }
    }
}

fn environment() -> Vec<(String, OsString)> {
    std::env::vars_os()
        .filter_map(|(name, value)| {
            let name = name.into_string().ok()?;
            name.starts_with(PREFIX).then_some((name, value))
        })
        .collect()
}
