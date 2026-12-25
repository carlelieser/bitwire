//! The wire error an application error becomes.

use bw_app::{AppError, PasswordRefusal};
use bw_core::api::settings::SettingLocked;
use bw_core::api::{ErrorCause, ErrorData, ErrorField, ErrorKind, RefusalDetail, RpcError};
use bw_core::ports::{AdapterFailure, PluginRefusal, PluginRefusalKind, StorageErrorKind};
use bw_core::text_bounds::TooLong;

#[cfg(test)]
mod data_folder_tests;

pub fn invalid_params(message: impl Into<String>) -> RpcError {
    RpcError::new(ErrorKind::InvalidParams, message)
}

/// A refused `plugin.*` call: the plugin and capability it concerns, and
/// for an unreadable package, the parameter that named it.
fn plugin_error(refusal: &PluginRefusal) -> RpcError {
    let mut data = ErrorData::of(AppError::plugin_kind(refusal.kind));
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
    let mut data = ErrorData::of(error.kind());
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
        AppError::DataFolderFull { volume } => {
            data.storage = Some(StorageErrorKind::NoSpace);
            data.volume = volume.as_ref().map(|volume| volume.as_str().to_owned());
        }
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

/// The typed data of a refused folder: where it is, and the rule it broke.
fn refused_folder(error: &AppError, data: &mut ErrorData) {
    match error {
        AppError::Category(refusal) => {
            data.field = Some(refusal.field.into());
            data.path = Some(refusal.path.clone());
            data.rule = refusal.folder.map(Into::into);
        }
        AppError::Folder(refusal) => {
            data.field = Some(refusal.field);
            data.path.clone_from(&refusal.path);
            data.rule = Some(refusal.rule.into());
        }
        _ => {}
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
        AppError::Limit(refusal) => {
            data.field = Some(refusal.field.into());
            data.rule = Some(refusal.rule.into());
        }
        AppError::Proxy { field, .. } => data.field = Some((*field).into()),
        AppError::Password(refusal) => password_refusal(*refusal, data),
        AppError::Pair { refusal, .. } => data.pair = Some((**refusal).clone()),
        AppError::FolderNotUnicode(field) => {
            data.field = Some(*field);
            data.detail = Some(RefusalDetail::FolderNotUnicode);
        }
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
        _ => refused_folder(error, data),
    }
}

/// The parameter a refused proxy password is about, and which rule.
fn password_refusal(refusal: PasswordRefusal, data: &mut ErrorData) {
    let (field, detail) = match refusal {
        PasswordRefusal::Empty => (ErrorField::Password, RefusalDetail::PasswordEmpty),
        PasswordRefusal::TooLong => (ErrorField::Password, RefusalDetail::PasswordTooLong),
        PasswordRefusal::UserNotSet => (ErrorField::ProxyManualUser, RefusalDetail::UserNotSet),
    };
    data.field = Some(field);
    data.detail = Some(detail);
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
