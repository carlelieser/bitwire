//! `plugin.*` (PLUGINS §7.5, §8): what the engine shows of installed and
//! inspected plugins. Every string a plugin chose is cut to the bounds of
//! [`text`] before it reaches a client.

mod calls;
pub mod text;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub use calls::{
    LogLevel, PluginCapabilityParams, PluginChangedEvent, PluginDone, PluginIdParams, PluginInspectParams,
    PluginInstallParams, PluginLogEntry, PluginLogsResult, PluginTask, PluginUninstallParams,
};

use crate::plugin::{Capability, Risk};

/// A capability by the name the manifest uses (PLUGINS §4).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum CapabilityName {
    #[serde(rename = "network")]
    Network,
    #[serde(rename = "sockets")]
    Sockets,
    #[serde(rename = "credentials")]
    Credentials,
    #[serde(rename = "storage")]
    Storage,
    #[serde(rename = "files.read")]
    FilesRead,
    #[serde(rename = "files.write")]
    FilesWrite,
    #[serde(rename = "files.fs")]
    FilesFs,
    #[serde(rename = "exec")]
    Exec,
    #[serde(rename = "engine.jobs")]
    EngineJobs,
    #[serde(rename = "notify")]
    Notify,
}

impl From<Capability> for CapabilityName {
    fn from(capability: Capability) -> Self {
        match capability {
            Capability::Network => Self::Network,
            Capability::Sockets => Self::Sockets,
            Capability::Credentials => Self::Credentials,
            Capability::Storage => Self::Storage,
            Capability::FilesRead => Self::FilesRead,
            Capability::FilesWrite => Self::FilesWrite,
            Capability::FilesFs => Self::FilesFs,
            Capability::Exec => Self::Exec,
            Capability::EngineJobs => Self::EngineJobs,
            Capability::Notify => Self::Notify,
        }
    }
}

impl From<CapabilityName> for Capability {
    fn from(name: CapabilityName) -> Self {
        match name {
            CapabilityName::Network => Self::Network,
            CapabilityName::Sockets => Self::Sockets,
            CapabilityName::Credentials => Self::Credentials,
            CapabilityName::Storage => Self::Storage,
            CapabilityName::FilesRead => Self::FilesRead,
            CapabilityName::FilesWrite => Self::FilesWrite,
            CapabilityName::FilesFs => Self::FilesFs,
            CapabilityName::Exec => Self::Exec,
            CapabilityName::EngineJobs => Self::EngineJobs,
            CapabilityName::Notify => Self::Notify,
        }
    }
}

/// How much a capability risks, as the install review shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum RiskLevel {
    Low,
    Medium,
    High,
}

impl From<Risk> for RiskLevel {
    fn from(risk: Risk) -> Self {
        match risk {
            Risk::Low => Self::Low,
            Risk::Medium => Self::Medium,
            Risk::High => Self::High,
        }
    }
}

/// How far `engine.jobs` reaches.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum EngineAccessLevel {
    Read,
    Write,
    Control,
}

/// What a capability is limited to; only the keys its kind uses are present.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CapabilityScope {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hosts: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ports: Option<Vec<u16>>,
    /// `hosts = "*"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_any_host: Option<bool>,
    /// `local = true`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_local: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keys: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub purpose: Option<String>,
    /// Bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quota: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub programs: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub access: Option<EngineAccessLevel>,
}

/// Whether the plugin may use a capability it asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum CapabilityState {
    Granted,
    Revoked,
    /// This engine does not provide it yet, or this device lacks it
    /// (PLUGINS §12); granting it changes nothing until it does.
    Unavailable,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CapabilityView {
    pub name: CapabilityName,
    pub scope: CapabilityScope,
    pub risk: RiskLevel,
    pub is_optional: bool,
    pub state: CapabilityState,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum PluginStatus {
    Enabled,
    Disabled,
    UpdateNeedsApproval,
    /// Turned off by the engine: its `init` failed, or it kept faulting.
    Faulted,
    Blocklisted,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Publisher {
    pub name: String,
    pub is_verified: bool,
}

/// One installed plugin, or one package `plugin.inspect` read.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PluginView {
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    /// The manifest's first author; a sideloaded package's is never verified.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub publisher: Option<Publisher>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub homepage: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub license: Option<String>,
    pub status: PluginStatus,
    /// Installed from a file rather than the registry.
    pub is_sideloaded: bool,
    /// It declares a `ui` extension.
    pub has_ui: bool,
    pub capabilities: Vec<CapabilityView>,
}

/// `plugin.list`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PluginListResult {
    pub plugins: Vec<PluginView>,
    /// `plugins.allow_sideload`: whether a package may be installed from a file.
    pub can_sideload: bool,
}

/// `plugin.inspect`: a package read and checked, nothing installed and
/// none of its code run. Its capabilities are all `revoked` or
/// `unavailable`, and its status `disabled`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PluginInspectResult {
    pub plugin: PluginView,
    pub extensions: Vec<ExtensionView>,
    pub verification: Verification,
    /// The package's SHA-256 content digest (PLUGINS §3), lowercase hex;
    /// `plugin.install` takes it back.
    pub package_hash: String,
}

/// One extension a package declares.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionView {
    pub kind: ExtensionKindName,
    pub name: String,
    /// `scheduled`: how often it runs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interval_seconds: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum ExtensionKindName {
    Resolver,
    Protocol,
    Signer,
    Verifier,
    PostProcessor,
    Notifier,
    Events,
    Scheduled,
    Ui,
}

impl From<crate::plugin::ExtensionKind> for ExtensionKindName {
    fn from(kind: crate::plugin::ExtensionKind) -> Self {
        use crate::plugin::ExtensionKind;
        match kind {
            ExtensionKind::Resolver => Self::Resolver,
            ExtensionKind::Protocol => Self::Protocol,
            ExtensionKind::RequestSigner => Self::Signer,
            ExtensionKind::Verifier => Self::Verifier,
            ExtensionKind::PostProcessor => Self::PostProcessor,
            ExtensionKind::Notifier => Self::Notifier,
            ExtensionKind::EventHandler => Self::Events,
            ExtensionKind::Scheduled => Self::Scheduled,
            ExtensionKind::Ui => Self::Ui,
        }
    }
}

/// Who vouches for a package. This engine does not check signatures yet,
/// so every sideloaded package is `unsigned`, whatever it carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum Verification {
    Verified,
    Signed,
    Unsigned,
}
