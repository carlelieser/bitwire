use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::CapabilityName;
use crate::plugin::PluginChange;

/// `plugin.inspect`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PluginInspectParams {
    /// An absolute path to a `.bwx` package on this device.
    pub path: String,
}

/// `plugin.install`: the package `plugin.inspect` read, bound to what the
/// person reviewed by its digest.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PluginInstallParams {
    pub path: String,
    /// `plugin.inspect`'s `packageHash`; a package that no longer has it is
    /// refused.
    pub package_hash: String,
}

/// `plugin.enable`, `plugin.disable`, and `plugin.logs`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PluginIdParams {
    pub id: String,
}

/// `plugin.uninstall`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PluginUninstallParams {
    pub id: String,
    /// Keep the secrets it saved under `credentials`.
    #[serde(default)]
    pub keep_credentials: bool,
}

/// `plugin.grant` and `plugin.revoke`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PluginCapabilityParams {
    pub id: String,
    pub capability: CapabilityName,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum LogLevel {
    Trace,
    Debug,
    Info,
    Warn,
    Error,
}

/// One line of a plugin's log, redacted and cut (PLUGINS §3.2).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PluginLogEntry {
    /// Unix seconds.
    pub at: i64,
    pub level: LogLevel,
    pub message: String,
}

/// A scheduled task: name, and last and next run in Unix seconds.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PluginTask {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_run_at: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_run_at: Option<i64>,
}

/// `plugin.logs`: the log since the engine started, and its counters.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PluginLogsResult {
    pub entries: Vec<PluginLogEntry>,
    /// Calls into the plugin since the engine started.
    pub calls: u64,
    /// Faults in the last 10 minutes.
    pub faults: u64,
    pub peak_memory_bytes: u64,
    pub dropped_events: u64,
    pub tasks: Vec<PluginTask>,
}

/// What `plugin.install`, `plugin.uninstall`, `plugin.enable`,
/// `plugin.disable`, `plugin.grant`, and `plugin.revoke` answer: `{}`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PluginDone {}

/// `plugin.changed`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PluginChangedEvent {
    pub seq: u64,
    pub id: String,
    pub change: PluginChange,
}
