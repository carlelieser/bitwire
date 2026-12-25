//! The settings' use cases: `settings.get`, `settings.patch`, and
//! `settings.reset`.

use bw_core::api::settings::{SettingsPatch, SettingsView};

use super::Engine;
use crate::{AppError, limits};

impl Engine {
    pub fn settings(&self) -> SettingsView {
        self.core.shared.settings.view()
    }

    /// Puts `keys`, or every setting but the category lists and `welcome.version`, back to its default.
    pub async fn reset_settings(&self, keys: Option<Vec<String>>) -> Result<SettingsView, AppError> {
        let shared = &self.core.shared;
        let before = self.download_limit();
        let kept = self.retention();
        let next = shared.settings.reset(&shared.jobs, keys).await?;
        shared.caps.sync(&shared.settings);
        limits::sync(shared, before);
        self.recheck_retention_if_changed(kept);
        Ok(next)
    }

    /// Applies `patch` to the settings, or changes nothing if any value is invalid.
    pub async fn patch_settings(&self, patch: &SettingsPatch) -> Result<SettingsView, AppError> {
        let shared = &self.core.shared;
        let before = self.download_limit();
        let kept = self.retention();
        let next = shared
            .settings
            .patch(&shared.jobs, shared.storage.as_ref(), patch)
            .await?;
        shared.caps.sync(&shared.settings);
        limits::sync(shared, before);
        self.recheck_retention_if_changed(kept);
        Ok(next)
    }
}
