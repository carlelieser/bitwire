//! The settings layers, later wins (ARCHITECTURE §12.4): built-in defaults,
//! `config.toml`, stored settings, `BITWIRE_*` variables, flags, then the
//! managed policy.

use std::ffi::OsString;
use std::fmt;
use std::path::PathBuf;

use bw_core::api::settings::{PolicyView, SettingLayer, SettingSource, SettingSources, variable_of};
use bw_core::ports::ManagedPolicy;
use serde_json::{Map, Value};

use super::categories::distinct_names;
use super::conflicts::find;
use super::keys::{KEYS, Key, Kind, key};
use super::parse::Reason;
use super::policy::PolicyLayer;
use super::values::{invalid, refused_value};
use crate::{AppError, Settings};

/// `config.toml` as read: its values by dotted key, such as
/// `connections.per_job`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ConfigFile {
    pub path: PathBuf,
    pub values: Map<String, Value>,
}

/// What the composition root read for the layers over the defaults.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Layers {
    pub file: Option<ConfigFile>,
    /// Variables by name; those that name no setting are left alone.
    pub environment: Vec<(String, OsString)>,
    /// `--set <key>=<value>` flags, as key and value.
    pub flags: Vec<(String, String)>,
    /// The machine's managed policy; it locks every key it names.
    pub policy: Option<ManagedPolicy>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Origin {
    File(PathBuf),
    Environment(String),
    Flag,
    Policy(String),
}

impl Origin {
    pub(super) fn source(&self) -> SettingSource {
        let layer = match self {
            Self::File(_) => SettingLayer::File,
            Self::Environment(_) => SettingLayer::Environment,
            Self::Flag => SettingLayer::Flag,
            Self::Policy(_) => SettingLayer::Policy,
        };
        SettingSource {
            layer,
            origin: Some(self.to_string()),
        }
    }
}

impl fmt::Display for Origin {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::File(path) => write!(formatter, "{}", path.display()),
            Self::Environment(name) => write!(formatter, "{name}"),
            Self::Flag => write!(formatter, "--set"),
            Self::Policy(origin) => write!(formatter, "{origin}"),
        }
    }
}

pub(super) struct Entry {
    pub key: &'static Key,
    pub value: Value,
    pub origin: Origin,
}

/// Every layer but the stored one, resolved to keys.
pub(crate) struct Resolved {
    defaults: Settings,
    /// `config.toml`, under the stored settings.
    pub(super) below: Vec<Entry>,
    /// Variables, then flags, over the stored settings.
    pub(super) above: Vec<Entry>,
    /// The managed policy, over everything.
    pub(super) policy: PolicyLayer,
}

impl Resolved {
    /// Refuses a key the file or a flag names that is not a setting, and a
    /// variable or flag whose text is not of its key's kind.
    pub fn new(defaults: Settings, layers: Layers) -> Result<Self, AppError> {
        let below = match layers.file {
            Some(file) => from_file(file)?,
            None => Vec::new(),
        };
        let mut above = from_environment(layers.environment)?;
        above.extend(from_flags(layers.flags)?);
        let policy = PolicyLayer::new(layers.policy)?;
        let mut resolved = Self {
            defaults,
            below,
            above,
            policy,
        };
        resolved.drop_overridden()?;
        Ok(resolved)
    }

    /// The settings in effect with `stored` between the file and the
    /// variables.
    pub fn effective(&self, stored: &Map<String, Value>) -> Result<Settings, AppError> {
        let settings = self.build(stored)?;
        distinct_names(&settings.categories).map_err(AppError::Category)?;
        match find(&settings) {
            Some(conflict) => Err(self.conflict_error(&conflict, stored)),
            None => Ok(settings),
        }
    }

    /// Every layer applied, each value checked alone.
    pub(super) fn build(&self, stored: &Map<String, Value>) -> Result<Settings, AppError> {
        let mut settings = self.defaults.clone();
        for entry in &self.below {
            apply(&mut settings, entry)?;
        }
        for (name, value) in stored {
            let key = key(name).ok_or_else(|| invalid(name, "is not a setting"))?;
            (key.set)(&mut settings, value).map_err(|refusal| refused_value(name, refusal))?;
        }
        for entry in self.above.iter().chain(&self.policy.entries) {
            apply(&mut settings, entry)?;
        }
        Ok(settings)
    }

    /// The layer each key's value comes from, with `stored` between the
    /// file and the variables.
    pub fn sources(&self, stored: &Map<String, Value>) -> SettingSources {
        KEYS.iter()
            .map(|key| (key.name.to_owned(), self.source(key.name, stored)))
            .collect()
    }

    pub(super) fn source(&self, name: &str, stored: &Map<String, Value>) -> SettingSource {
        let named = |entry: &&Entry| entry.key.name == name;
        if let Some(entry) = self.fixing(name) {
            return entry.origin.source();
        }
        if stored.contains_key(name) {
            return SettingSource {
                layer: SettingLayer::Stored,
                origin: None,
            };
        }
        match self.below.iter().find(named) {
            Some(entry) => entry.origin.source(),
            None => SettingSource {
                layer: SettingLayer::Default,
                origin: None,
            },
        }
    }

    /// The entry of the topmost layer that sets `name` over the stored
    /// settings.
    fn fixing(&self, name: &str) -> Option<&Entry> {
        let named = |entry: &&Entry| entry.key.name == name;
        self.policy
            .entries
            .iter()
            .find(named)
            .or_else(|| self.above.iter().rev().find(named))
    }

    /// Refuses a stored change to a key a later layer sets, which would
    /// not take effect.
    pub fn check_changeable(&self, name: &str) -> Result<(), AppError> {
        match self.fixing(name) {
            Some(entry) => Err(locked(entry)),
            None => Ok(()),
        }
    }

    /// The managed policy and what it names that is left out.
    pub fn policy(&self) -> Option<PolicyView> {
        self.policy.view()
    }

    /// Refuses a reset of a key the policy locks.
    pub fn check_resettable(&self, name: &str) -> Result<(), AppError> {
        match self.policy.entry(name) {
            Some(entry) => Err(locked(entry)),
            None => Ok(()),
        }
    }
}

fn locked(entry: &Entry) -> AppError {
    AppError::Locked {
        key: entry.key.name.to_owned(),
        layer: entry.origin.source().layer,
        origin: entry.origin.to_string(),
    }
}

fn apply(settings: &mut Settings, entry: &Entry) -> Result<(), AppError> {
    (entry.key.set)(settings, &entry.value)
        .map_err(|refusal| refused(&entry.origin, entry.key.name, &refusal.to_string()))
}

pub(super) fn refused(origin: &Origin, name: &str, reason: &str) -> AppError {
    let message = format!("{origin}: {name} {reason}");
    match origin {
        Origin::Policy(_) => AppError::InvalidPolicy(message),
        _ => AppError::InvalidInput(message),
    }
}

fn from_file(file: ConfigFile) -> Result<Vec<Entry>, AppError> {
    let origin = Origin::File(file.path);
    file.values
        .into_iter()
        .map(|(name, value)| {
            let key = key(&name).ok_or_else(|| refused(&origin, &name, "is not a setting"))?;
            let origin = origin.clone();
            Ok(Entry { key, value, origin })
        })
        .collect()
}

/// `BITWIRE_` and the key in capitals with `_` for `.`:
/// `BITWIRE_CONNECTIONS_PER_JOB`.
fn variable(key: &Key) -> String {
    variable_of(key.name)
}

fn from_environment(variables: Vec<(String, OsString)>) -> Result<Vec<Entry>, AppError> {
    let named = variables.into_iter().filter_map(|(name, text)| {
        let key = KEYS.iter().find(|key| variable(key) == name)?;
        Some((key, text, Origin::Environment(name)))
    });
    named
        .map(|(key, text, origin)| {
            let text = text
                .to_str()
                .ok_or_else(|| refused(&origin, key.name, "is not valid UTF-8"))?;
            from_text(key, text, origin)
        })
        .collect()
}

fn from_flags(flags: Vec<(String, String)>) -> Result<Vec<Entry>, AppError> {
    flags
        .into_iter()
        .map(|(name, text)| {
            let key = key(&name).ok_or_else(|| refused(&Origin::Flag, &name, "is not a setting"))?;
            from_text(key, &text, Origin::Flag)
        })
        .collect()
}

pub(super) fn from_text(key: &'static Key, text: &str, origin: Origin) -> Result<Entry, AppError> {
    let value = typed(key.kind, text).map_err(|reason| refused(&origin, key.name, &reason))?;
    Ok(Entry { key, value, origin })
}

fn typed(kind: Kind, text: &str) -> Result<Value, Reason> {
    match kind {
        Kind::Number => text
            .parse::<u64>()
            .map(Value::from)
            .map_err(|_| "must be a whole number".to_owned()),
        Kind::Switch => text
            .parse::<bool>()
            .map(Value::Bool)
            .map_err(|_| "must be true or false".to_owned()),
        Kind::Text => Ok(Value::String(text.to_owned())),
        Kind::List => Ok(list(text)),
        Kind::Json => serde_json::from_str(text).map_err(|_| "must be JSON".to_owned()),
    }
}

/// `a, b` as `["a", "b"]`; blank text is the empty list.
fn list(text: &str) -> Value {
    if text.trim().is_empty() {
        return Value::Array(Vec::new());
    }
    text.split(',').map(|item| Value::from(item.trim())).collect()
}
