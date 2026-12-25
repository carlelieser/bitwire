//! The wire error an application error becomes.

use bw_app::AppError;
use bw_core::api::settings::SettingLocked;
use bw_core::api::{ErrorCause, ErrorData, ErrorField, ErrorKind, RpcError};
use bw_core::ports::{AdapterFailure, PluginRefusal, PluginRefusalKind};
use bw_core::text_bounds::TooLong;

pub fn invalid_params(message: impl Into<String>) -> RpcError {
    RpcError::new(ErrorKind::InvalidParams, message)
}

fn error_kind(error: &AppError) -> ErrorKind {
    match error {
        AppError::UnknownJob(_) | AppError::UnknownQueue(_) | AppError::UnknownRemoval(_) => {
            ErrorKind::NotFound
        }
        AppError::Duplicate(_) => ErrorKind::Duplicate,
        AppError::AddKey { .. } => ErrorKind::InvalidParams,
        AppError::NotAllowed { .. } => ErrorKind::InvalidState,
        AppError::InvalidInput(_)
        | AppError::TooLong(_)
        | AppError::PathTooLong { .. }
        | AppError::InvalidPolicy(_)
        | AppError::RequestOption(_)
        | AppError::Category(_)
        | AppError::Locked { .. }
        | AppError::Limit(_)
        | AppError::Retention(_)
        | AppError::Setting(_)
        | AppError::Proxy { .. }
        | AppError::NameTaken(_)
        | AppError::NamesExhausted(_)
        | AppError::FolderClaimed { .. }
        | AppError::Torrent(_)
        | AppError::Adapter(_) => ErrorKind::InvalidInput,
        AppError::Unsupported { .. } => ErrorKind::UnsupportedLocator,
        AppError::Storage(_) | AppError::Credentials(_) => ErrorKind::Storage,
        AppError::State(_) => ErrorKind::Internal,
        AppError::Plugin(refusal) => plugin_kind(refusal.kind),
        AppError::Stopping => ErrorKind::Busy,
        AppError::ConnectionsInUse(_) => ErrorKind::ConnectionsInUse,
        AppError::HostBusy(_) => ErrorKind::HostBusy,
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
    fill(&mut data, &error);
    RpcError::with_data(data, error.to_string())
}

/// The typed facts `error` carries beyond its kind.
fn fill(data: &mut ErrorData, error: &AppError) {
    match error {
        AppError::Adapter(failure) | AppError::Credentials(failure) => data.error = Some(cause(failure)),
        AppError::Duplicate(job) => data.job_id = Some(job.to_string()),
        AppError::NameTaken(name) | AppError::NamesExhausted(name) => data.taken_name = Some(name.clone()),
        AppError::FolderClaimed {
            torrent,
            row,
            is_by_category,
        } => {
            data.field = Some(ErrorField::Directory);
            data.path = Some(folder_path(*row, *is_by_category));
            data.job_id = Some(torrent.to_string());
        }
        AppError::Storage(storage) => data.storage = Some(storage.kind),
        AppError::Locked { key, layer, .. } => {
            data.locked = Some(SettingLocked {
                key: key.clone(),
                layer: *layer,
            });
        }
        _ => refused_value(error, data),
    }
}

/// Where a folder inside a torrent's is in `job.add`'s params: the row,
/// as for a folder too long, when its category chose it, else the call's.
fn folder_path(row: Option<usize>, is_by_category: bool) -> String {
    match row {
        Some(row) if is_by_category => format!("inputs[{row}]"),
        _ => "options.directory".to_owned(),
    }
}

/// The typed data of a refused value: where it is, and the rule it broke
/// or what its setting allows.
fn refused_value(error: &AppError, data: &mut ErrorData) {
    match error {
        AppError::RequestOption(refusal) => {
            data.field = Some(refusal.field.into());
            data.path = Some(refusal.path.clone());
        }
        AppError::Category(refusal) => {
            data.field = Some(refusal.field.into());
            data.path = Some(refusal.path.clone());
        }
        AppError::Limit(refusal) => {
            data.field = Some(refusal.field.into());
            data.rule = Some(refusal.rule.into());
        }
        AppError::Proxy { field, .. } => data.field = Some((*field).into()),
        AppError::Unsupported { rule: Some(rule), .. } => data.rule = Some((*rule).into()),
        AppError::Retention(rule) => {
            data.field = Some(ErrorField::HistoryRetention);
            data.rule = Some((*rule).into());
        }
        AppError::Setting(refusal) => {
            data.path = Some(refusal.key.clone());
            data.allowed = Some(refusal.allowed.clone());
        }
        AppError::TooLong(refusal) | AppError::PathTooLong { refusal, .. } => {
            *data = too_long_data(*refusal);
        }
        AppError::AddKey { row, .. } => {
            data.field = Some(ErrorField::Key);
            data.path = Some(crate::add::key_path(*row));
        }
        AppError::ConnectionsInUse(limit) => data.limit = Some(*limit),
        AppError::HostBusy(retry_at) => data.retry_at = Some(retry_at.0),
        _ => {}
    }
}

/// Why a call that reached the source failed, as a failed job says it.
fn cause(failure: &AdapterFailure) -> ErrorCause {
    ErrorCause {
        kind: failure.kind,
        status: failure.status,
        detail: failure.detail,
        challenge: failure.challenge.as_deref().cloned(),
    }
}

/// A link or folder past its bound, at `path` in the params.
pub fn too_long(refusal: TooLong, path: &str) -> RpcError {
    let mut data = too_long_data(refusal);
    data.path = Some(path.to_owned());
    RpcError::with_data(data, refusal.to_string())
}

fn too_long_data(refusal: TooLong) -> ErrorData {
    let mut data = ErrorData::of(ErrorKind::InvalidInput);
    data.field = ErrorField::of_text(refusal.text);
    data.size = Some(refusal.into());
    data
}
