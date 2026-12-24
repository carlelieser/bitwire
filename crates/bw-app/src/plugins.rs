//! `plugin.*` (PLUGINS §8): the plugin port does the work; these apply
//! the settings and publish what changed.

use std::path::PathBuf;

use bw_core::api::plugin::{PluginInspectResult, PluginListResult, PluginLogsResult};
use bw_core::plugin::{PluginChange, PluginId};
use bw_core::ports::{DomainEvent, Grant, PluginInstall};

use crate::{AppError, Engine};

impl Engine {
    /// Reads a package without installing it or running its code.
    pub async fn inspect_plugin(&self, path: PathBuf) -> Result<PluginInspectResult, AppError> {
        Ok(self.core.shared.plugins.inspect(path).await?)
    }

    /// Installs the package at `path` if it still has `package_hash`, under
    /// `plugins.allow_sideload`.
    pub async fn install_plugin(&self, path: PathBuf, package_hash: String) -> Result<PluginId, AppError> {
        let install = PluginInstall {
            path,
            package_hash,
            can_sideload: self.core.shared.settings.get().allow_sideload,
        };
        let (id, change) = self.core.shared.plugins.install(install).await?;
        self.publish(&id, PluginChange::Installed);
        if change == PluginChange::Faulted {
            self.publish(&id, PluginChange::Faulted);
        }
        Ok(id)
    }

    pub async fn uninstall_plugin(&self, id: &PluginId) -> Result<(), AppError> {
        self.core.shared.plugins.uninstall(id).await?;
        self.publish(id, PluginChange::Uninstalled);
        Ok(())
    }

    /// Starts it; `Faulted` when its `init` failed and it stays off.
    pub async fn enable_plugin(&self, id: &PluginId) -> Result<PluginChange, AppError> {
        let change = self.core.shared.plugins.enable(id).await?;
        self.publish(id, change);
        Ok(change)
    }

    pub async fn disable_plugin(&self, id: &PluginId) -> Result<(), AppError> {
        self.core.shared.plugins.disable(id).await?;
        self.publish(id, PluginChange::Disabled);
        Ok(())
    }

    pub async fn set_plugin_grant(&self, id: &PluginId, grant: Grant) -> Result<PluginChange, AppError> {
        let change = self.core.shared.plugins.set_grant(id, grant).await?;
        self.publish(id, change);
        Ok(change)
    }

    pub async fn plugins(&self) -> Result<PluginListResult, AppError> {
        Ok(PluginListResult {
            plugins: self.core.shared.plugins.list().await?,
            can_sideload: self.core.shared.settings.get().allow_sideload,
        })
    }

    pub async fn plugin_logs(&self, id: &PluginId) -> Result<PluginLogsResult, AppError> {
        Ok(self.core.shared.plugins.logs(id).await?)
    }

    fn publish(&self, id: &PluginId, change: PluginChange) {
        let event = DomainEvent::PluginChanged {
            plugin: id.clone(),
            change,
        };
        self.core.shared.jobs.events.publish(event);
    }
}
