use std::fmt;
use std::path::PathBuf;

use async_trait::async_trait;

use crate::api::plugin::{PluginInspectResult, PluginLogsResult, PluginView};
use crate::plugin::{Capability, PluginChange, PluginId};

/// The plugins this engine runs (PLUGINS §8): installing sideloaded
/// packages, turning them on and off, and what they may do. The adapter
/// keeps the running instances; the use cases publish what changed.
#[async_trait]
pub trait PluginsPort: Send + Sync {
    /// Reads and checks a package without installing it or running any of
    /// its code.
    async fn inspect(&self, path: PathBuf) -> Result<PluginInspectResult, PluginRefusal>;

    /// Installs the package at `path` if its hash is still `package_hash`,
    /// with the capabilities it requires granted, and turns it on.
    /// Answers `Faulted` when it was stored but its `init` failed.
    async fn install(&self, install: PluginInstall) -> Result<(PluginId, PluginChange), PluginRefusal>;

    async fn uninstall(&self, id: &PluginId) -> Result<(), PluginRefusal>;

    /// Starts it; answers `Faulted` when its `init` failed and it stays off.
    async fn enable(&self, id: &PluginId) -> Result<PluginChange, PluginRefusal>;

    async fn disable(&self, id: &PluginId) -> Result<(), PluginRefusal>;

    /// Grants or revokes one capability the manifest asks for; a running
    /// plugin is restarted under the new grants.
    async fn set_grant(&self, id: &PluginId, grant: Grant) -> Result<PluginChange, PluginRefusal>;

    async fn list(&self) -> Result<Vec<PluginView>, PluginRefusal>;

    async fn logs(&self, id: &PluginId) -> Result<PluginLogsResult, PluginRefusal>;
}

/// `plugin.install`, with the setting that allows it.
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
    /// The path is not an absolute path to a readable file.
    UnreadablePath,
    /// The package or its component is refused; the message says why.
    InvalidPackage,
    /// The package changed since it was inspected.
    DigestMismatch,
    /// `plugins.allow_sideload` is off.
    SideloadingOff,
    /// The manifest does not ask for the capability.
    NotRequested,
    /// The manifest requires a capability this engine does not provide.
    UnsupportedCapability,
    /// The engine's plugin host could not be created, so it runs none.
    HostUnavailable,
    Store,
}

/// Why a `plugin.*` call was refused.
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
