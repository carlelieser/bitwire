//! The wire error an application error becomes.

use bw_app::AppError;
use bw_core::api::settings::SettingLocked;
use bw_core::api::{ErrorCause, ErrorData, ErrorKind, RpcError};
use bw_core::ports::{PluginRefusal, PluginRefusalKind};

pub fn invalid_params(message: impl Into<String>) -> RpcError {
    RpcError::new(ErrorKind::InvalidParams, message)
}

fn error_kind(error: &AppError) -> ErrorKind {
    match error {
        AppError::UnknownJob(_) | AppError::UnknownQueue(_) | AppError::UnknownRemoval(_) => {
            ErrorKind::NotFound
        }
        AppError::Duplicate(_) => ErrorKind::Duplicate,
        AppError::NotAllowed { .. } => ErrorKind::InvalidState,
        AppError::InvalidInput(_)
        | AppError::InvalidPolicy(_)
        | AppError::RequestOption(_)
        | AppError::Category(_)
        | AppError::Locked { .. }
        | AppError::Limit(_)
        | AppError::Setting(_)
        | AppError::NameTaken(_)
        | AppError::Adapter(_) => ErrorKind::InvalidInput,
        AppError::Unsupported { .. } => ErrorKind::UnsupportedLocator,
        AppError::Storage(_) | AppError::Credentials(_) => ErrorKind::Storage,
        AppError::State(_) => ErrorKind::Internal,
        AppError::Plugin(refusal) => plugin_kind(refusal.kind),
    }
}

fn plugin_kind(kind: PluginRefusalKind) -> ErrorKind {
    match kind {
        PluginRefusalKind::UnknownPlugin => ErrorKind::NotFound,
        PluginRefusalKind::AlreadyInstalled => ErrorKind::Duplicate,
        PluginRefusalKind::UnreadablePath => ErrorKind::InvalidInput,
        PluginRefusalKind::InvalidPackage
        | PluginRefusalKind::DigestMismatch
        | PluginRefusalKind::SideloadingOff
        | PluginRefusalKind::UnsupportedCapability
        | PluginRefusalKind::HostUnavailable => ErrorKind::Plugin,
        PluginRefusalKind::NotRequested => ErrorKind::CapabilityDenied,
        PluginRefusalKind::Store => ErrorKind::Internal,
    }
}

/// A refused `plugin.*` call: the plugin and capability it concerns, and
/// for an unreadable package, the parameter that named it.
fn plugin_error(refusal: &PluginRefusal) -> RpcError {
    let mut data = ErrorData::of(plugin_kind(refusal.kind));
    data.plugin_id = refusal.plugin.as_ref().map(ToString::to_string);
    data.capability = refusal.capability.map(Into::into);
    if refusal.kind == PluginRefusalKind::UnreadablePath {
        data.path = Some("path".to_owned());
    }
    RpcError::with_data(data, refusal.message.clone())
}

pub fn app_error(error: AppError) -> RpcError {
    match error {
        AppError::Plugin(refusal) => plugin_error(&refusal),
        other => job_error(other),
    }
}

fn job_error(error: AppError) -> RpcError {
    let mut data = ErrorData::of(error_kind(&error));
    match &error {
        AppError::Adapter(failure) | AppError::Credentials(failure) => {
            data.error = Some(ErrorCause {
                kind: failure.kind,
                status: failure.status,
                detail: failure.detail,
                challenge: failure.challenge.as_deref().cloned(),
            });
        }
        AppError::Duplicate(job) => data.job_id = Some(job.to_string()),
        AppError::NameTaken(name) => data.taken_name = Some(name.clone()),
        AppError::Storage(storage) => data.storage = Some(storage.kind),
        AppError::RequestOption(refusal) => {
            data.field = Some(refusal.field.into());
            data.path = Some(refusal.path.clone());
        }
        AppError::Category(refusal) => {
            data.field = Some(refusal.field.into());
            data.path = Some(refusal.path.clone());
        }
        AppError::Locked { key, layer, .. } => {
            data.locked = Some(SettingLocked {
                key: key.clone(),
                layer: *layer,
            });
        }
        AppError::Limit(refusal) => {
            data.field = Some(refusal.field.into());
            data.rule = Some(refusal.rule);
        }
        AppError::Setting(refusal) => {
            data.path = Some(refusal.key.clone());
            data.allowed = Some(refusal.allowed.clone());
        }
        _ => {}
    }
    RpcError::with_data(data, error.to_string())
}
