//! Reads the `config.toml` and `BITWIRE_*` settings layers
//! (ARCHITECTURE §12.4); the application checks and merges them.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::io;

use bw_app::{ConfigFile, Layers};
use bw_core::own_path::OwnPath;
use bw_core::ports::ManagedPolicy;
use bw_core::{dotted, paths};
use toml::de::{DeTable, DeValue};

use crate::start_error::ConfigFileRefusal;
use crate::{EngineConfig, StartError};

const PREFIX: &str = "BITWIRE_";

/// The layers, and the `config.toml` the first of them is read from, which
/// a refusal of one of its values names.
pub struct Read {
    pub layers: Layers,
    pub file: OwnPath,
}

pub fn read(config: &EngineConfig) -> Result<Read, StartError> {
    let file = config.roots().config().join(paths::CONFIG_FILE);
    let layers = Layers {
        file: read_file(&file)?,
        environment: settings_variables(config.environment.iter().cloned()),
        flags: config.settings_flags.clone(),
        policy: read_policy(config)?,
    };
    Ok(Read { layers, file })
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
fn read_file(own: &OwnPath) -> Result<Option<ConfigFile>, StartError> {
    let path = own.full();
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(source) => {
            return Err(StartError::Io {
                action: "read",
                path: own.clone(),
                source,
            });
        }
    };
    let table = text
        .parse::<toml::Table>()
        .map_err(|error| StartError::ConfigFile(Box::new(not_toml(own, &text, &error))))?;
    let json = serde_json::to_value(table).expect("a TOML table converts to JSON");
    Ok(Some(ConfigFile {
        path: path.to_owned(),
        values: dotted::flatten(json),
        positions: positions(&text),
    }))
}

/// Where each dotted key of `text` is written, as `dotted::flatten` names
/// the keys: the line and column of its last part.
fn positions(text: &str) -> BTreeMap<String, (usize, usize)> {
    let mut positions = Positions {
        text,
        found: BTreeMap::new(),
    };
    if let Ok(table) = DeTable::parse(text) {
        positions.add("", table.get_ref());
    }
    positions.found
}

/// The keys of `text` found so far, by where each is written.
struct Positions<'t> {
    text: &'t str,
    found: BTreeMap<String, (usize, usize)>,
}

impl Positions<'_> {
    /// Each key of `table`, under `prefix`, and those of its tables.
    fn add(&mut self, prefix: &str, table: &DeTable<'_>) {
        for (key, value) in table {
            let name = match prefix {
                "" => key.get_ref().to_string(),
                _ => format!("{prefix}.{}", key.get_ref()),
            };
            match value.get_ref() {
                DeValue::Table(inner) => self.add(&name, inner),
                _ => {
                    let at = line_and_column(self.text, key.span().start);
                    self.found.insert(name, at);
                }
            }
        }
    }
}

/// Where `text`, the file `own`, stops being TOML, and the parser's
/// message, which quotes none of it; never the parser error's `Display`,
/// which quotes the line (A-123).
fn not_toml(own: &OwnPath, text: &str, error: &toml::de::Error) -> ConfigFileRefusal {
    ConfigFileRefusal {
        file: own.clone(),
        at: error.span().map(|span| line_and_column(text, span.start)),
        message: error.message().to_owned(),
    }
}

/// The line and column, from 1, of the byte `at` of `text`; the column
/// counts characters.
fn line_and_column(text: &str, at: usize) -> (usize, usize) {
    let before = text.get(..at).unwrap_or(text);
    let line_start = before.rfind('\n').map_or(0, |newline| newline + 1);
    let line = before.matches('\n').count() + 1;
    (line, before[line_start..].chars().count() + 1)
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
