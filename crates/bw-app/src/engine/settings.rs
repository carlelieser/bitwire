//! The settings' use cases: `settings.get`, `settings.patch`,
//! `settings.reset`, and the manual proxy's password.

use std::sync::Arc;

use bw_core::api::settings::{SettingsPatch, SettingsView};
use bw_core::ports::AdapterFailure;
use bw_core::request::Secret;

use super::Engine;
use crate::{AppError, limits};

impl Engine {
    pub fn settings(&self) -> SettingsView {
        let shared = &self.core.shared;
        shared.settings.view(&shared.proxy_password)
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
        self.settle_password();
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
        self.settle_password();
        Ok(next)
    }

    /// Keeps the manual proxy's password in the credential store, in place
    /// of any saved, for the proxy in effect; refused while
    /// `proxy.manual.user` is unset, and for a password that is empty or
    /// over 1,024 bytes.
    pub async fn set_proxy_password(&self, password: &Secret) -> Result<SettingsView, AppError> {
        let shared = &self.core.shared;
        shared.settings.save_password(shared, password).await
    }

    /// Deletes the manual proxy's saved password, if there is one.
    pub async fn clear_proxy_password(&self) -> Result<SettingsView, AppError> {
        let shared = &self.core.shared;
        shared.settings.clear_password(shared).await
    }

    /// The manual proxy's password to sign in with, for the proxy in
    /// effect: what the proxy's connector calls at its first need. One
    /// saved for another proxy, or owed a delete, is never read from the
    /// store; it fails as `proxy_sign_in_needed`, as none saved does.
    pub async fn proxy_password_to_send(&self) -> Result<Secret, AdapterFailure> {
        let shared = &self.core.shared;
        let proxy = shared.settings.get().proxy.clone();
        shared.proxy_password.to_send(&proxy).await
    }

    /// Deletes, beside the write that just changed the proxy, a password
    /// saved for the proxy before it, so no write waits on the store.
    fn settle_password(&self) {
        let core = Arc::clone(&self.core);
        tokio::spawn(async move { core.shared.settings.settle(&core.shared).await });
    }
}
