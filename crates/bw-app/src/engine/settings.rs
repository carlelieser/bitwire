use std::sync::Arc;

use bw_core::api::proxy::ProxyRoute;
use bw_core::api::settings::{SettingsPatch, SettingsView};
use bw_core::ports::AdapterFailure;
use bw_core::proxy::Route;
use bw_core::request::Secret;

use super::Engine;
use crate::{AppError, limits};

impl Engine {
    pub fn settings(&self) -> SettingsView {
        let shared = &self.core.shared;
        shared.settings.view(&shared.proxy_password)
    }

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

    pub async fn set_proxy_password(&self, password: &Secret) -> Result<SettingsView, AppError> {
        let shared = &self.core.shared;
        shared.settings.save_password(shared, password).await
    }

    pub async fn clear_proxy_password(&self) -> Result<SettingsView, AppError> {
        let shared = &self.core.shared;
        shared.settings.clear_password(shared).await
    }

    /// A password saved for another proxy, or owed a delete, is never read
    /// from the store; it fails as `proxy_sign_in_needed`, as none saved does.
    pub async fn proxy_password_to_send(&self) -> Result<Secret, AdapterFailure> {
        let shared = &self.core.shared;
        let proxy = shared.settings.get().proxy.clone();
        shared.proxy_password.to_send(&proxy).await
    }

    /// Which proxy applies to `url`, by the same rule downloads use.
    /// A manual proxy with a user but no saved password is `Unusable`.
    pub async fn proxy_for(&self, url: &str) -> Result<ProxyRoute, AppError> {
        let parsed = url::Url::parse(url).map_err(|_| AppError::InvalidInput("url is not a URL".into()))?;
        let Some(host) = parsed.host() else {
            return Err(AppError::InvalidInput("url has no host".into()));
        };
        let shared = &self.core.shared;
        let settings = shared.settings.get();
        let route = settings.proxy.settings().route_for(&host);
        match route {
            Route::Direct => Ok(ProxyRoute::Direct),
            Route::Unusable => Ok(ProxyRoute::Unusable),
            Route::Through(manual) => {
                let password = match &settings.proxy.user {
                    None => None,
                    Some(_) => shared
                        .proxy_password
                        .to_send(&settings.proxy)
                        .await
                        .ok()
                        .map(|secret| secret),
                };
                let password = match (settings.proxy.user.is_some(), password) {
                    (true, None) => return Ok(ProxyRoute::Unusable),
                    (_, password) => password,
                };
                Ok(ProxyRoute::Manual {
                    kind: manual.kind,
                    host: manual.host.to_string(),
                    port: manual.port,
                    user: settings.proxy.user.clone(),
                    password,
                })
            }
        }
    }

    /// Runs beside the write that changed the proxy, so no write waits on
    /// the store.
    fn settle_password(&self) {
        let core = Arc::clone(&self.core);
        tokio::spawn(async move { core.shared.settings.settle(&core.shared).await });
    }
}
