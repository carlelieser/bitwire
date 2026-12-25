//! Reads the `config.toml` and `BITWIRE_*` settings layers
//! (ARCHITECTURE §12.4); the application checks and merges them.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::io;

use bw_app::{ConfigFile, Layers, NotPrivate};
use bw_core::exit::Part;
use bw_core::own_path::OwnPath;
use bw_core::ports::ManagedPolicy;
use bw_core::text_position::{NOT_UTF8, line_and_column, utf8_or_position};
use bw_core::{dotted, paths};
use bw_private::{ConfigFolder, ConfigPart, ConfigState};
use toml::de::{DeTable, DeValue};

use crate::start_error::ConfigFileRefusal;
use crate::{EngineConfig, StartError};

const PREFIX: &str = "BITWIRE_";

/// The layers, and the `config.toml` the first of them is read from, which
/// a refusal of one of its values names, and whether it is private.
pub struct Read {
    pub layers: Layers,
    pub file: OwnPath,
    pub state: ConfigState,
}

pub fn read(config: &EngineConfig) -> Result<Read, StartError> {
    let file = config.roots().config().join(paths::CONFIG_FILE);
    let state = bw_private::ensure_config_private(file.full(), config_folder(config)).map_err(|part| {
        let part = match part {
            ConfigPart::File => Part::File,
            ConfigPart::Folder => Part::Folder,
        };
        StartError::ConfigOpen {
            file: file.clone(),
            part,
        }
    })?;
    let not_private = match &state {
        ConfigState::NotPrivate { reason } => Some(NotPrivate {
            reason: reason.clone(),
        }),
        ConfigState::Absent | ConfigState::Private => None,
    };
    let layers = Layers {
        file: read_file(&file)?.map(|read| ConfigFile { not_private, ..read }),
        environment: settings_variables(config.environment.iter().cloned()),
        flags: config.settings_flags.clone(),
        policy: read_policy(config)?,
    };
    Ok(Read { layers, file, state })
}

/// Bitwire's own folder for `config.toml` is the platform's,
/// `<config dir>/bitwire`, unless it is the data folder, which is checked
/// already; any other, such as one `--config-dir` names, is shared and
/// never changed (A-167).
fn config_folder(config: &EngineConfig) -> ConfigFolder {
    let is_platforms = dirs::config_dir().is_some_and(|base| paths::config_dir(&base) == config.config_dir());
    if is_platforms && config.config_dir() != config.data_dir() {
        ConfigFolder::Own
    } else {
        ConfigFolder::Shared
    }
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
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(source) => {
            return Err(StartError::Io {
                action: "read",
                path: own.clone(),
                source,
            });
        }
    };
    let text = utf8_or_position(&bytes).map_err(|at| {
        StartError::ConfigFile(Box::new(ConfigFileRefusal {
            file: own.clone(),
            at: Some(at),
            message: NOT_UTF8.to_owned(),
        }))
    })?;
    let table = text
        .parse::<toml::Table>()
        .map_err(|error| StartError::ConfigFile(Box::new(not_toml(own, text, &error))))?;
    let json = serde_json::to_value(table).expect("a TOML table converts to JSON");
    Ok(Some(ConfigFile {
        path: path.to_owned(),
        values: dotted::flatten(json),
        positions: positions(text),
        not_private: None,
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
