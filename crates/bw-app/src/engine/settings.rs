//! The settings' use cases: `settings.get`, `settings.patch`,
//! `settings.reset`, and the manual proxy's password.

use bw_core::api::settings::{SettingsPatch, SettingsView};
use bw_core::request::Secret;

use super::Engine;
use crate::{AppError, limits};

impl Engine {
    pub fn settings(&self) -> SettingsView {
        let shared = &self.core.shared;
        shared.settings.view(shared.proxy_password.is_saved())
    }

    /// Puts `keys`, or every setting but the category lists and `welcome.version`, back to its default.
    pub async fn reset_settings(&self, keys: Option<Vec<String>>) -> Result<SettingsView, AppError> {
        let shared = &self.core.shared;
        let before = self.download_limit();
        let kept = self.retention();
        let next = shared.settings.reset(shared, keys).await?;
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
        let next = shared.settings.patch(shared, patch).await?;
        shared.caps.sync(&shared.settings);
        limits::sync(shared, before);
        self.recheck_retention_if_changed(kept);
        Ok(next)
    }

    /// Keeps the manual proxy's password in the credential store, in place
    /// of any saved; refused while `proxy.manual.user` is unset, and for a
    /// password that is empty or over 1,024 bytes.
    pub async fn set_proxy_password(&self, password: &Secret) -> Result<SettingsView, AppError> {
        let shared = &self.core.shared;
        shared.settings.save_password(shared, password).await
    }

    /// Deletes the manual proxy's saved password, if there is one.
    pub async fn clear_proxy_password(&self) -> Result<SettingsView, AppError> {
        let shared = &self.core.shared;
        shared.settings.clear_password(shared).await
    }
}
