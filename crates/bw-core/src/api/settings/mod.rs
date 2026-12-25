//! `settings.get`, `settings.patch`, and `settings.reset`: the engine settings by their
//! dotted keys (ARCHITECTURE §12.4). Sizes and durations are text, as in
//! `config.toml`: `"1MiB"`, `"5m"`.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

mod categories;
mod not_private;
mod patch;
mod text;
mod view;

pub use categories::CategorySetting;
pub use not_private::{CONFIG_NOT_PRIVATE_HINT, config_not_private_warning};
pub use view::{
    CategoriesSettings, ChecksumSettings, ClipboardSettings, ConnectionsSettings, EngineSettings,
    HistorySettings, LimitsSettings, PluginsSettings, ProxySettings, ResumeSettings, RetrySettings,
    SettingsView, StorageSettings, TelemetrySettings, TlsSettings, UpdateSettings, WelcomeSettings,
};

/// The most connections one job may hold (`connections.per_job`, and a
/// job's own `maxConnections`).
pub const MAX_CONNECTIONS_PER_JOB: u16 = 32;
pub use patch::SettingsPatch;
pub use text::{
    ABSENT_WHEN_UNLIMITED, KEYS_WITHOUT_DEFAULT, KindRefusal, SETTING_KINDS, SettingKind, kind_of,
};

/// Which releases the desktop app offers (`update.channel`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum UpdateChannel {
    #[default]
    Stable,
    /// Earlier releases too, and stable ones once they are newer.
    Beta,
}

/// What to do when the stored bytes cannot be confirmed against the source
/// (`resume.on_remote_change`, ARCHITECTURE §7.3).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum RemoteChange {
    /// Fetch every byte again.
    #[default]
    Restart,
    /// Fail the job with `remote_changed`.
    Fail,
    /// Keep the stored bytes and fetch only what is missing.
    Trust,
}

/// The layer a setting's value comes from (ARCHITECTURE §12.4), lowest first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum SettingLayer {
    /// The built-in default.
    Default,
    /// `config.toml`.
    File,
    /// Stored by `settings.patch`.
    Stored,
    /// A `BITWIRE_*` variable. It fixes the value: `settings.patch` refuses the key.
    Environment,
    /// A `--set` flag. It fixes the value: `settings.patch` refuses the key.
    Flag,
    /// The machine's managed policy, above every other layer. It locks the
    /// key: `settings.patch` and `settings.reset` refuse it.
    Policy,
}

/// The key a refused change named and the layer that fixes its value
/// (`data.locked` of an `invalid_input` error).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SettingLocked {
    pub key: String,
    pub layer: SettingLayer,
}

/// The variable that sets `key`: `BITWIRE_` and the key in capitals with `_`
/// for `.`, such as `BITWIRE_CONNECTIONS_PER_JOB`.
pub fn variable_of(key: &str) -> String {
    format!("BITWIRE_{}", key.to_uppercase().replace('.', "_"))
}

/// Where one setting's value comes from.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SettingSource {
    pub layer: SettingLayer,
    /// The file path, variable name, or `--set` that holds the value;
    /// absent for defaults and stored values.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<String>,
}

/// Why a layer's entry is not in effect although the policy is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum IgnoredReason {
    /// This version has no setting of that name, such as a key a newer one
    /// has.
    NoSuchSetting,
    /// The value conflicts with one the policy fixes; the policy's wins.
    ConflictsWithPolicy,
}

/// An entry of a layer that is left out of what is in effect.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct IgnoredSetting {
    pub key: String,
    /// The layer that holds the entry.
    pub layer: SettingLayer,
    pub reason: IgnoredReason,
}

/// The managed policy in effect (ARCHITECTURE §12.4), absent when the
/// machine has none.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PolicyView {
    /// The file or registry key it was read from.
    pub origin: String,
    /// What the engine left out, so an administrator can see a key a
    /// policy names for another version.
    pub ignored_keys: Vec<IgnoredSetting>,
}

/// What the engine's start left out of the settings, as typed data for a
/// client to word (ARCHITECTURE §12.4).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum StartWarning {
    /// Keys checked together disagreed with their stored values in
    /// effect, so none of those is: each of `keys` has its value from
    /// another layer, or its default. When only one key of the rule was
    /// left out, `other` is the rule's other key as it is in effect, with
    /// its value and where it comes from.
    SettingsPairRefused {
        keys: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        other: Option<PairMember>,
    },
    /// A built-in category has the name of one of the person's, so it is
    /// not in use, nor listed, until the clash is gone; `names` are the
    /// person's category names that clash. Both lists stay stored.
    BuiltinCategorySetAside { names: Vec<String> },
    /// `config.toml` was read though others may read it, as it could not
    /// be made private (A-167, P-139): `path`, in full, and the system's
    /// `reason` when it gave one.
    ConfigNotPrivate {
        path: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
    },
}

/// The member of a pair of keys that a refused write was checked against,
/// and where its value comes from (`data.pair` of an `invalid_input`
/// error). `keys` are the pair in the order its rule reads them: the
/// first must not be longer than, or as long as, the second.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PairRefusal {
    pub keys: Vec<String>,
    pub other: PairMember,
}

/// One key of a pair, with its value as `settings.get` shows it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PairMember {
    pub key: String,
    pub value: String,
    pub source: SettingSource,
}

/// Where each setting comes from, by its key.
pub type SettingSources = BTreeMap<String, SettingSource>;

/// `settings.reset`: back to the defaults.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SettingsResetParams {
    /// The keys to reset, such as `connections.per_job`; every one but the categories and `welcome.version` when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keys: Option<Vec<String>>,
}

/// The `settings.changed` notification.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SettingsChangedEvent {
    pub seq: u64,
    pub settings: SettingsView,
}
