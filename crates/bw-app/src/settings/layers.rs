//! The settings layers, later wins (ARCHITECTURE §12.4): built-in defaults,
//! `config.toml`, stored settings, `BITWIRE_*` variables, flags, then the
//! managed policy.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fmt;
use std::path::PathBuf;

use bw_core::api::settings::{PolicyView, SettingLayer, SettingSource, SettingSources, StartWarning};
use bw_core::ports::ManagedPolicy;
use serde_json::{Map, Value};

use super::conflicts::Moment;
use super::entries::{from_environment, from_file, from_flags, refused_entry};
use super::keys::{KEYS, Key, key};
use super::pairs::{Effect, first_broken};
use super::policy::PolicyLayer;
use super::values::{invalid, refused_value};
use crate::{AppError, Settings};

mod debug;

/// `config.toml` as read: its values by dotted key, such as
/// `connections.per_job`, and where each key is written.
#[derive(Clone, Default, PartialEq)]
pub struct ConfigFile {
    pub path: PathBuf,
    pub values: Map<String, Value>,
    /// The line and column, from 1, of each dotted key; a refusal of its
    /// value names them, never the value.
    pub positions: BTreeMap<String, (usize, usize)>,
    /// Others may read it and it could not be made private (A-167): the
    /// system's reason, when it gave one. `settings.get` lists it once in
    /// `startWarnings` (P-139).
    pub not_private: Option<NotPrivate>,
}

/// Why `config.toml` was read though others may read it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NotPrivate {
    pub reason: Option<String>,
}

impl ConfigFile {
    /// The start warning a file that others may read gives, naming it in full.
    pub(super) fn start_warning(&self) -> Option<StartWarning> {
        let not_private = self.not_private.as_ref()?;
        Some(StartWarning::ConfigNotPrivate {
            path: self.path.display().to_string(),
            reason: not_private.reason.clone(),
        })
    }
}

/// What the composition root read for the layers over the defaults.
#[derive(Clone, Default, PartialEq)]
pub struct Layers {
    pub file: Option<ConfigFile>,
    /// Variables by name; those that name no setting are left alone.
    pub environment: Vec<(String, OsString)>,
    /// `--set <key>=<value>` flags, as key and value.
    pub flags: Vec<(String, String)>,
    /// The machine's managed policy; it locks every key it names.
    pub policy: Option<ManagedPolicy>,
}

#[derive(Clone, PartialEq, Eq)]
pub(super) enum Origin {
    /// The file, and where in it the entry's key is written.
    File {
        path: PathBuf,
        at: Option<(usize, usize)>,
    },
    Environment(String),
    Flag,
    Policy(String),
}

impl Origin {
    pub(super) fn source(&self) -> SettingSource {
        let layer = match self {
            Self::File { .. } => SettingLayer::File,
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
            Self::File { path, .. } => write!(formatter, "{}", path.display()),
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
    pub(super) fn effective(&self, stored: &Map<String, Value>) -> Result<Effect, AppError> {
        let settings = self.build(stored)?;
        match first_broken(&settings) {
            Some(broken) => Err(self.pair_error(broken, stored, Moment::Start)),
            None => Ok(Effect::of(settings)),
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

    /// The built-in defaults, under every layer.
    pub fn defaults(&self) -> &Settings {
        &self.defaults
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
    (entry.key.set)(settings, &entry.value).map_err(|refusal| refused_entry(entry, &refusal))
}
