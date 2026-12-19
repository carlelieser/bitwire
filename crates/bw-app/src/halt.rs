//! Turning port errors into the reasons an attempt halts.

use bw_core::job::JobErrorKind;
use bw_core::ports::{AdapterFailure, ProtocolError, Retry, StorageError, StorageErrorKind};

use crate::AppError;
use crate::actor::Halt;

pub(crate) fn no_adapter() -> Halt {
    Halt::from(AdapterFailure::new(
        JobErrorKind::NoSource,
        Retry::Fatal,
        "no protocol adapter handles this input",
    ))
}

pub(crate) fn protocol_failure(error: ProtocolError) -> Halt {
    match error {
        ProtocolError::Failed(failure) => Halt::from(failure),
        ProtocolError::NeedsInput(_) => Halt::NeedsInput,
    }
}

pub(crate) fn storage_halt(error: StorageError) -> Halt {
    if error.kind == StorageErrorKind::NoSpace {
        return Halt::DiskFull;
    }
    Halt::from(AdapterFailure::new(
        JobErrorKind::Storage,
        Retry::Fatal,
        error.to_string(),
    ))
}

pub(crate) fn state_failure(error: bw_core::ports::StateError) -> Halt {
    app_failure(AppError::State(error))
}

pub(crate) fn app_failure(error: AppError) -> Halt {
    match error {
        AppError::UnknownJob(_) | AppError::NotAllowed { .. } => Halt::Gone,
        other => Halt::from(AdapterFailure::new(
            JobErrorKind::Storage,
            Retry::Fatal,
            other.to_string(),
        )),
    }
}

pub(crate) fn invalid_target(error: AppError) -> Halt {
    Halt::from(AdapterFailure::new(
        JobErrorKind::Storage,
        Retry::Fatal,
        error.to_string(),
    ))
}
