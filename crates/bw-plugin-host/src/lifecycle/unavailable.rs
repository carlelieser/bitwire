//! The plugins of an engine whose plugin host could not be created: the
//! engine still runs, with no plugin installed and none installable
//! (ADR-0005: a plugin fault never takes the engine down).

use std::path::PathBuf;

use async_trait::async_trait;
use bw_core::api::plugin::{PluginInspectResult, PluginLogsResult, PluginView};
use bw_core::plugin::{PluginChange, PluginId};
use bw_core::ports::{Grant, PluginInstall, PluginRefusal, PluginRefusalKind, PluginsPort};

/// Lists nothing and refuses every other call with why the host is missing.
pub struct Unavailable {
    reason: String,
}

impl Unavailable {
    pub fn new(reason: impl Into<String>) -> Self {
        Self {
            reason: reason.into(),
        }
    }

    fn refusal(&self) -> PluginRefusal {
        let reason = format!("the plugin host could not start: {}", self.reason);
        PluginRefusal::new(PluginRefusalKind::HostUnavailable, reason)
    }
}

#[async_trait]
impl PluginsPort for Unavailable {
    async fn inspect(&self, _path: PathBuf) -> Result<PluginInspectResult, PluginRefusal> {
        Err(self.refusal())
    }

    async fn install(&self, _install: PluginInstall) -> Result<(PluginId, PluginChange), PluginRefusal> {
        Err(self.refusal())
    }

    async fn uninstall(&self, id: &PluginId) -> Result<(), PluginRefusal> {
        Err(self.refusal().of(id))
    }

    async fn enable(&self, id: &PluginId) -> Result<PluginChange, PluginRefusal> {
        Err(self.refusal().of(id))
    }

    async fn disable(&self, id: &PluginId) -> Result<(), PluginRefusal> {
        Err(self.refusal().of(id))
    }

    async fn set_grant(&self, id: &PluginId, _grant: Grant) -> Result<PluginChange, PluginRefusal> {
        Err(self.refusal().of(id))
    }

    async fn list(&self) -> Result<Vec<PluginView>, PluginRefusal> {
        Ok(Vec::new())
    }

    async fn logs(&self, id: &PluginId) -> Result<PluginLogsResult, PluginRefusal> {
        Err(self.refusal().of(id))
    }
}
