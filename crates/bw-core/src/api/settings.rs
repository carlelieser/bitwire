//! `settings.get`, `settings.patch`, and `settings.reset`: the engine settings by their
//! dotted keys (ARCHITECTURE §12.4). Sizes and durations are text, as in
//! `config.toml`: `"1MiB"`, `"5m"`.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::path::ConflictPolicy;
use crate::ports::Preallocate;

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
    /// Whether `job.probe` looks for a checksum file published next to the URL.
    #[serde(rename = "checksum.sidecar_discovery")]
    pub sidecar_discovery: bool,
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
    /// The engine's download limit per second, such as `"5MB"`; absent is
    /// unlimited.
    #[serde(rename = "limits.download", default, skip_serializing_if = "Option::is_none")]
    pub download_limit: Option<String>,
    /// The limits per second the tray and status bar offer, slowest first.
    #[serde(rename = "limits.presets", default)]
    pub limit_presets: Vec<String>,
    /// The layer each setting above comes from, by its key.
    pub sources: SettingSources,
    /// The managed policy, when the machine has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub policy: Option<PolicyView>,
}

/// `settings.patch`: the keys to change. Every value is checked before
/// any is applied; one invalid value changes nothing.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SettingsPatch {
    #[serde(
        rename = "connections.per_job",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub connections_per_job: Option<u16>,
    #[serde(
        rename = "connections.per_host",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub connections_per_host: Option<u16>,
    #[serde(
        rename = "connections.global",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub connections_global: Option<u16>,
    #[serde(
        rename = "connections.min_segment",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub min_segment: Option<String>,
    #[serde(
        rename = "connections.read_timeout",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub read_timeout: Option<String>,
    #[serde(
        rename = "connections.stall_after",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub stall_after: Option<String>,
    #[serde(
        rename = "retry.max_attempts",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub max_attempts: Option<u32>,
    #[serde(rename = "retry.base", default, skip_serializing_if = "Option::is_none")]
    pub retry_base: Option<String>,
    #[serde(rename = "retry.cap", default, skip_serializing_if = "Option::is_none")]
    pub retry_cap: Option<String>,
    #[serde(rename = "retry.max_after", default, skip_serializing_if = "Option::is_none")]
    pub retry_max_after: Option<String>,
    #[serde(
        rename = "resume.on_remote_change",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub on_remote_change: Option<RemoteChange>,
    #[serde(
        rename = "storage.preallocate",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub preallocate: Option<Preallocate>,
    #[serde(rename = "storage.conflict", default, skip_serializing_if = "Option::is_none")]
    pub conflict: Option<ConflictPolicy>,
    #[serde(
        rename = "storage.default_dir",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub default_dir: Option<String>,
    #[serde(
        rename = "checksum.sidecar_discovery",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub sidecar_discovery: Option<bool>,
    #[serde(
        rename = "clipboard.enabled",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub clipboard_enabled: Option<bool>,
    #[serde(
        rename = "clipboard.extensions",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub clipboard_extensions: Option<Vec<String>>,
    #[serde(rename = "update.check", default, skip_serializing_if = "Option::is_none")]
    pub update_check: Option<bool>,
    #[serde(rename = "update.channel", default, skip_serializing_if = "Option::is_none")]
    pub update_channel: Option<UpdateChannel>,
    /// The whole list, replacing the one in effect.
    #[serde(
        rename = "tls.insecure_hosts",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub insecure_hosts: Option<Vec<String>>,
    /// 1KB to 100GB per second, or `null` for unlimited.
    #[serde(
        rename = "limits.download",
        default,
        deserialize_with = "super::queue::present",
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(extend("x-clearable" = true))]
    pub download_limit: Option<Option<String>>,
    /// At most 8 limits, each 1KB to 100GB per second; the whole list,
    /// replacing the one in effect.
    #[serde(rename = "limits.presets", default, skip_serializing_if = "Option::is_none")]
    pub limit_presets: Option<Vec<String>>,
}

/// `settings.reset`: back to the defaults.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SettingsResetParams {
    /// The keys to reset, such as `connections.per_job`; every one when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keys: Option<Vec<String>>,
}

/// The `settings.changed` notification.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SettingsChangedEvent {
    pub seq: u64,
    pub settings: SettingsView,
}
