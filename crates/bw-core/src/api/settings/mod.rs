//! `settings.get`, `settings.patch`, and `settings.reset`: the engine settings by their
//! dotted keys (ARCHITECTURE §12.4). Sizes and durations are text, as in
//! `config.toml`: `"1MiB"`, `"5m"`.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::path::ConflictPolicy;
use crate::ports::Preallocate;
use crate::proxy::{ProxyKind, ProxyMode};

mod categories;
mod patch;
mod text;

pub use categories::CategorySetting;

/// The most connections one job may hold (`connections.per_job`, and a
/// job's own `maxConnections`).
pub const MAX_CONNECTIONS_PER_JOB: u16 = 32;
pub use patch::SettingsPatch;
pub use text::{
    ABSENT_WHEN_UNLIMITED, KEYS_WITHOUT_DEFAULT, KindRefusal, READ_ONLY_KEYS, SETTING_KINDS, SettingKind,
    kind_of,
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

/// How the manual proxy signs in, as `settings.get` shows it: the user
/// name, and whether a password is saved, never the password itself.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ProxySignInView {
    /// The user name the manual proxy signs in with; absent until set.
    #[serde(
        rename = "proxy.manual.user",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub user: Option<String>,
    /// Whether the credential store holds the manual proxy's password, set
    /// by `proxy.setPassword`; read only, and never in `settings.patch`.
    #[serde(rename = "proxy.manual.passwordSaved")]
    pub password_saved: bool,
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

/// Where each setting comes from, by its key.
pub type SettingSources = BTreeMap<String, SettingSource>;

/// Every engine setting in effect; also the `settings.changed` payload.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SettingsView {
    #[serde(rename = "connections.per_job")]
    pub connections_per_job: u16,
    #[serde(rename = "connections.per_host")]
    pub connections_per_host: u16,
    #[serde(rename = "connections.global")]
    pub connections_global: u16,
    #[serde(rename = "connections.min_segment")]
    pub min_segment: String,
    #[serde(rename = "connections.read_timeout")]
    pub read_timeout: String,
    #[serde(rename = "connections.stall_after")]
    pub stall_after: String,
    #[serde(rename = "retry.max_attempts")]
    pub max_attempts: u32,
    #[serde(rename = "retry.base")]
    pub retry_base: String,
    #[serde(rename = "retry.cap")]
    pub retry_cap: String,
    #[serde(rename = "retry.max_after")]
    pub retry_max_after: String,
    #[serde(rename = "resume.on_remote_change")]
    pub on_remote_change: RemoteChange,
    #[serde(rename = "storage.preallocate")]
    pub preallocate: Preallocate,
    /// What a job does when a file already has its name.
    #[serde(rename = "storage.conflict")]
    pub conflict: ConflictPolicy,
    #[serde(rename = "storage.default_dir")]
    pub default_dir: String,
    /// Whether a job with no folder of its own or its queue's goes to its
    /// category's folder.
    #[serde(rename = "storage.sort_by_category")]
    pub sort_by_category: bool,
    /// The built-in categories, each once, in the order they are matched.
    #[serde(rename = "categories.builtin")]
    pub categories_builtin: Vec<CategorySetting>,
    /// The person's categories, matched before the built-in ones.
    #[serde(rename = "categories.user")]
    pub categories_user: Vec<CategorySetting>,
    /// Whether `job.probe` looks for a checksum file published next to the URL.
    #[serde(rename = "checksum.sidecar_discovery")]
    pub sidecar_discovery: bool,
    /// How long finished downloads stay in the history: `"forever"`,
    /// `"30d"`, or `"500 items"`.
    #[serde(rename = "history.retention")]
    pub history_retention: String,
    /// Whether the desktop app watches the clipboard for links to offer.
    #[serde(rename = "clipboard.enabled")]
    pub clipboard_enabled: bool,
    /// The file extensions the clipboard monitor offers, lowercase and without a dot.
    #[serde(rename = "clipboard.extensions")]
    pub clipboard_extensions: Vec<String>,
    /// Whether the desktop app looks for updates by itself.
    #[serde(rename = "update.check")]
    pub update_check: bool,
    #[serde(rename = "update.channel")]
    pub update_channel: UpdateChannel,
    /// Hosts whose certificates are not checked: exact host names or IP
    /// addresses in canonical form, sorted.
    #[serde(rename = "tls.insecure_hosts")]
    pub insecure_hosts: Vec<String>,
    /// Where connections take their proxy from.
    #[serde(rename = "proxy.mode")]
    pub proxy_mode: ProxyMode,
    #[serde(rename = "proxy.manual.type")]
    pub proxy_type: ProxyKind,
    /// The manual proxy's host name or IP address; absent until set.
    #[serde(
        rename = "proxy.manual.host",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub proxy_host: Option<String>,
    /// The manual proxy's port; absent until set.
    #[serde(
        rename = "proxy.manual.port",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub proxy_port: Option<u16>,
    /// Whether a SOCKS5 proxy looks up the names of targets.
    #[serde(rename = "proxy.remote_dns")]
    pub proxy_remote_dns: bool,
    #[serde(flatten)]
    pub proxy_sign_in: ProxySignInView,
    /// What goes direct, in canonical form and in order: hosts, `*.domain`
    /// or `.domain`, addresses, and CIDR ranges.
    #[serde(rename = "proxy.bypass")]
    pub proxy_bypass: Vec<String>,
    /// The engine's download limit per second, such as `"5MB"`; absent is
    /// unlimited.
    #[serde(rename = "limits.download", default, skip_serializing_if = "Option::is_none")]
    pub download_limit: Option<String>,
    /// The limits per second the tray and status bar offer, slowest first.
    #[serde(rename = "limits.presets", default)]
    pub limit_presets: Vec<String>,
    /// How long the engine runs with no client and no work before it
    /// exits, such as `"10m"`, or `"never"`.
    #[serde(rename = "engine.idle_exit")]
    pub idle_exit: String,
    /// Whether a plugin may be installed from a file.
    #[serde(rename = "plugins.allow_sideload")]
    pub allow_sideload: bool,
    /// The welcome flow last finished or skipped; 0 until one is.
    #[serde(rename = "welcome.version")]
    pub welcome_version: u32,
    /// The layer each setting above comes from, by its key.
    pub sources: SettingSources,
    /// The managed policy, when the machine has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub policy: Option<PolicyView>,
}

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
