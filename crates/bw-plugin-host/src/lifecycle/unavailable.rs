//! A plugin fault never takes the engine down, so an engine without a
//! plugin host still runs.

use std::path::PathBuf;

use async_trait::async_trait;
use bw_core::api::plugin::{PluginInspectResult, PluginLogsResult, PluginView};
use bw_core::plugin::{PluginChange, PluginId};
use bw_core::ports::{Grant, PluginInstall, PluginRefusal, PluginRefusalKind, PluginsPort};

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

    async fn fault_counts_last_24_hours(&self) -> Result<Vec<(PluginId, u64)>, PluginRefusal> {
        Ok(Vec::new())
    }

    async fn logs(&self, id: &PluginId) -> Result<PluginLogsResult, PluginRefusal> {
        Err(self.refusal().of(id))
    }
}
