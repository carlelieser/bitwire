//! The wire error an application error becomes.

use bw_app::AppError;
use bw_core::api::settings::SettingLocked;
use bw_core::api::{ErrorCause, ErrorData, ErrorField, ErrorKind, RpcError};
use bw_core::ports::StateErrorKind;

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
        | AppError::NameTaken(_)
        | AppError::Adapter(_) => ErrorKind::InvalidInput,
        AppError::Unsupported(_) => ErrorKind::UnsupportedLocator,
        AppError::Storage(_) | AppError::Credentials(_) => ErrorKind::Storage,
        AppError::State(state) if state.kind == StateErrorKind::InvalidQuery => ErrorKind::InvalidParams,
        AppError::State(_) => ErrorKind::Internal,
    }
}

pub fn app_error(error: AppError) -> RpcError {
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
        // Only a cursor of another order makes a query invalid; the wire
        // refuses those first, so this is the store's own check.
        AppError::State(state) if state.kind == StateErrorKind::InvalidQuery => {
            data.field = Some(ErrorField::Cursor);
        }
        _ => {}
    }
    RpcError::with_data(data, error.to_string())
}
