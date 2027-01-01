use std::fmt;
use std::path::PathBuf;

use async_trait::async_trait;

use crate::api::plugin::{PluginInspectResult, PluginLogsResult, PluginView};
use crate::plugin::{Capability, PluginChange, PluginId};

/// The adapter keeps the running instances; the use cases publish what changed.
#[async_trait]
pub trait PluginsPort: Send + Sync {
    /// Runs none of the package's code.
    async fn inspect(&self, path: PathBuf) -> Result<PluginInspectResult, PluginRefusal>;

    /// Only while its hash is still `package_hash`. Answers `Faulted` when it
    /// was stored but its `init` failed.
    async fn install(&self, install: PluginInstall) -> Result<(PluginId, PluginChange), PluginRefusal>;

    async fn uninstall(&self, id: &PluginId) -> Result<(), PluginRefusal>;

    /// Answers `Faulted` when its `init` failed and it stays off.
    async fn enable(&self, id: &PluginId) -> Result<PluginChange, PluginRefusal>;

    async fn disable(&self, id: &PluginId) -> Result<(), PluginRefusal>;

    /// A running plugin restarts under the new grants.
    async fn set_grant(&self, id: &PluginId, grant: Grant) -> Result<PluginChange, PluginRefusal>;

    async fn list(&self) -> Result<Vec<PluginView>, PluginRefusal>;

    /// Faults in the last 24 h, by plugin, omitting plugins with none.
    /// In memory only: no fault survives a restart. The ring is bounded,
    /// so a count can under-report for a plugin that faults very often.
    async fn fault_counts_last_24_hours(&self) -> Result<Vec<(PluginId, u64)>, PluginRefusal>;

    async fn logs(&self, id: &PluginId) -> Result<PluginLogsResult, PluginRefusal>;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginInstall {
    pub path: PathBuf,
    pub package_hash: String,
    pub can_sideload: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grant {
    pub capability: Capability,
    pub is_granted: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PluginRefusalKind {
    UnknownPlugin,
    AlreadyInstalled,
    UnreadablePath,
    InvalidPackage,
    DigestMismatch,
    SideloadingOff,
    NotRequested,
    UnsupportedCapability,
    HostUnavailable,
    Store,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginRefusal {
    pub kind: PluginRefusalKind,
    pub plugin: Option<PluginId>,
    pub capability: Option<Capability>,
    pub message: String,
}

impl PluginRefusal {
    pub fn new(kind: PluginRefusalKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            plugin: None,
            capability: None,
            message: message.into(),
        }
    }

    #[must_use]
    pub fn of(mut self, plugin: &PluginId) -> Self {
        self.plugin = Some(plugin.clone());
        self
    }

    #[must_use]
    pub fn about(mut self, capability: Capability) -> Self {
        self.capability = Some(capability);
        self
    }
}

impl fmt::Display for PluginRefusal {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for PluginRefusal {}
