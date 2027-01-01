use std::path::PathBuf;
use std::sync::Mutex;

use async_trait::async_trait;
use bw_core::api::plugin::{PluginInspectResult, PluginLogsResult, PluginView};
use bw_core::plugin::{PluginChange, PluginId};
use bw_core::ports::{Grant, PluginInstall, PluginRefusal, PluginRefusalKind, PluginsPort};

/// Records each install it refused, for tests of the settings passed down.
#[derive(Debug, Default)]
pub struct NoPlugins {
    installs: Mutex<Vec<PluginInstall>>,
}

impl NoPlugins {
    pub fn installs(&self) -> Vec<PluginInstall> {
        self.installs.lock().expect("installs lock").clone()
    }
}

fn unknown(id: &PluginId) -> PluginRefusal {
    PluginRefusal::new(
        PluginRefusalKind::UnknownPlugin,
        format!("no plugin {id} is installed"),
    )
    .of(id)
}

fn no_host() -> PluginRefusal {
    PluginRefusal::new(PluginRefusalKind::InvalidPackage, "this engine runs no plugins")
}

#[async_trait]
impl PluginsPort for NoPlugins {
    async fn inspect(&self, _path: PathBuf) -> Result<PluginInspectResult, PluginRefusal> {
        Err(no_host())
    }

    async fn install(&self, install: PluginInstall) -> Result<(PluginId, PluginChange), PluginRefusal> {
        self.installs.lock().expect("installs lock").push(install);
        Err(no_host())
    }

    async fn uninstall(&self, id: &PluginId) -> Result<(), PluginRefusal> {
        Err(unknown(id))
    }

    async fn enable(&self, id: &PluginId) -> Result<PluginChange, PluginRefusal> {
        Err(unknown(id))
    }

    async fn disable(&self, id: &PluginId) -> Result<(), PluginRefusal> {
        Err(unknown(id))
    }

    async fn set_grant(&self, id: &PluginId, _grant: Grant) -> Result<PluginChange, PluginRefusal> {
        Err(unknown(id))
    }

    async fn list(&self) -> Result<Vec<PluginView>, PluginRefusal> {
        Ok(Vec::new())
    }

    async fn fault_counts_last_24_hours(&self) -> Result<Vec<(PluginId, u64)>, PluginRefusal> {
        Ok(Vec::new())
    }

    async fn logs(&self, id: &PluginId) -> Result<PluginLogsResult, PluginRefusal> {
        Err(unknown(id))
    }
}
