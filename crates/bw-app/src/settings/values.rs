//! The settings in effect as `settings.get` shows them, and the refusals
//! of a value.

use std::path::Path;
use std::time::Duration;

use bw_core::api::settings::{CategorySetting, ProxySignInView, SettingSources, SettingsView};
use bw_core::category::Category;
use bw_core::ports::{StorageErrorKind, StoragePort};
use bw_core::setting_rules::SettingRefusal;
use bw_core::units::{format_duration, format_rate, format_size};

use super::parse::Refusal;
use crate::{AppError, Settings};

pub(crate) fn view(settings: &Settings, sources: SettingSources, is_password_saved: bool) -> SettingsView {
    SettingsView {
        connections_per_job: u16::try_from(settings.connections_per_job).unwrap_or(u16::MAX),
        connections_per_host: u16::try_from(settings.connections_per_host).unwrap_or(u16::MAX),
        connections_global: u16::try_from(settings.connections_global).unwrap_or(u16::MAX),
        min_segment: format_size(settings.min_segment),
        read_timeout: format_duration(settings.read_timeout),
        stall_after: format_duration(settings.stall_after),
        max_attempts: settings.max_attempts,
        retry_base: format_duration(settings.retry_base),
        retry_cap: format_duration(settings.retry_cap),
        retry_max_after: format_duration(settings.retry_max_after),
        on_remote_change: settings.on_remote_change,
        preallocate: settings.preallocate,
        conflict: settings.conflict,
        default_dir: settings.default_dir.display().to_string(),
        sort_by_category: settings.sort_by_category,
        categories_builtin: category_settings(&settings.categories.builtin),
        categories_user: category_settings(&settings.categories.user),
        sidecar_discovery: settings.sidecar_discovery,
        history_retention: settings.history_retention.to_string(),
        clipboard_enabled: settings.clipboard_enabled,
        clipboard_extensions: settings.clipboard_extensions.clone(),
        update_check: settings.update_check,
        update_channel: settings.update_channel,
        insecure_hosts: settings.insecure_hosts.names().map(str::to_owned).collect(),
        proxy_mode: settings.proxy.mode,
        proxy_type: settings.proxy.kind,
        proxy_host: settings.proxy.host.as_ref().map(ToString::to_string),
        proxy_port: settings.proxy.port,
        proxy_remote_dns: settings.proxy.remote_dns,
        proxy_sign_in: sign_in(settings, is_password_saved),
        proxy_bypass: settings.proxy.bypass.entries().map(str::to_owned).collect(),
        download_limit: settings.download_limit.map(format_rate),
        limit_presets: settings.limit_presets.iter().copied().map(format_rate).collect(),
        idle_exit: idle_exit_text(settings.idle_exit),
        allow_sideload: settings.allow_sideload,
        welcome_version: settings.welcome_version,
        sources,
        policy: None,
    }
}

fn sign_in(settings: &Settings, is_password_saved: bool) -> ProxySignInView {
    ProxySignInView {
        user: settings.proxy.user.clone(),
        password_saved: is_password_saved,
    }
}

fn category_settings(categories: &[Category]) -> Vec<CategorySetting> {
    categories.iter().map(CategorySetting::from).collect()
}

/// `engine.idle_exit` as written: a duration, or `never`.
fn idle_exit_text(idle_exit: Option<Duration>) -> String {
    idle_exit.map_or_else(|| "never".to_owned(), format_duration)
}

/// Refuses a folder that is missing or cannot be written to.
pub(crate) async fn usable_folder(storage: &dyn StoragePort, folder: &Path) -> Result<(), AppError> {
    match folder_problem(storage, folder).await? {
        Some(reason) => Err(invalid("storage.default_dir", reason)),
        None => Ok(()),
    }
}

/// Why `folder` cannot take downloads: it is missing or cannot be written
/// to; `None` when it can.
pub(crate) async fn folder_problem(
    storage: &dyn StoragePort,
    folder: &Path,
) -> Result<Option<&'static str>, AppError> {
    let Err(error) = storage.check_folder(folder).await else {
        return Ok(None);
    };
    match error.kind {
        StorageErrorKind::NotFound => Ok(Some("is not an existing folder")),
        StorageErrorKind::PermissionDenied => Ok(Some("is not writable")),
        _ => Err(AppError::Storage(error)),
    }
}

pub(crate) fn invalid(key: &str, reason: &str) -> AppError {
    AppError::InvalidInput(format!("{key} {reason}"))
}

/// A refused value of `key`; a speed limit's and `history.retention`'s
/// carry their rule.
pub(crate) fn refused_value(key: &str, refusal: Refusal) -> AppError {
    match refusal {
        Refusal::Reason(reason) => invalid(key, &reason),
        Refusal::Allowed(allowed) => AppError::Setting(SettingRefusal {
            key: key.to_owned(),
            allowed,
        }),
        Refusal::Limit(refusal) => AppError::Limit(refusal),
        Refusal::Category(refusal) => AppError::Category(refusal),
        Refusal::Retention(rule) => AppError::Retention(rule),
        Refusal::Proxy(field, reason) => AppError::Proxy {
            field,
            reason: format!("{key} {reason}"),
        },
    }
}
