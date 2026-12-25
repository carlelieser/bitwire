//! Turning port errors into the reasons an attempt halts.

use bw_core::job::JobErrorKind;
use bw_core::path::ConflictPolicy;
use bw_core::ports::{
    AdapterFailure, FailureDetail, ProtocolError, Retry, StorageError, StorageErrorKind, StorageFault,
};

use crate::AppError;
use crate::actor::Halt;

pub(crate) fn no_adapter() -> Halt {
    Halt::from(AdapterFailure::new(
        JobErrorKind::NoSource,
        Retry::Fatal,
        "no protocol adapter handles this input",
    ))
}

/// A file has the job's name, and the job's `policy` keeps that file.
pub(crate) fn file_exists(policy: ConflictPolicy) -> Halt {
    conflict(policy, "a file already has this name")
}

/// A link or a file has a torrent job's folder name; no policy writes
/// through or over it, so the detail is its own under every policy.
pub(crate) fn root_in_the_way() -> Halt {
    let failure = AdapterFailure::new(
        JobErrorKind::FileExists,
        Retry::Fatal,
        "a link or a file has the torrent's folder name",
    );
    Halt::from(failure.with_detail(FailureDetail::FileInTheWay))
}

/// Something has the job's name; the detail names a policy that keeps it.
fn conflict(policy: ConflictPolicy, message: &str) -> Halt {
    let failure = AdapterFailure::new(JobErrorKind::FileExists, Retry::Fatal, message);
    let detail = match policy {
        ConflictPolicy::Skip => Some(FailureDetail::ConflictSkip),
        ConflictPolicy::Fail => Some(FailureDetail::ConflictFail),
        ConflictPolicy::Rename | ConflictPolicy::Overwrite => None,
    };
    Halt::from(AdapterFailure { detail, ..failure })
}

/// Every numbered name of the job's is taken in its folder.
pub(crate) fn names_exhausted() -> Halt {
    let failure = AdapterFailure::new(
        JobErrorKind::FileExists,
        Retry::Fatal,
        "every numbered name up to (9999) is taken",
    );
    Halt::from(failure.with_detail(FailureDetail::NamesExhausted))
}

/// A folder has the job's name; no policy replaces a folder.
pub(crate) fn folder_in_the_way() -> Halt {
    let failure = AdapterFailure::new(JobErrorKind::FileExists, Retry::Fatal, "a folder has this name");
    Halt::from(failure.with_detail(FailureDetail::FolderInTheWay))
}

pub(crate) fn protocol_failure(error: ProtocolError) -> Halt {
    match error {
        ProtocolError::Failed(failure) => Halt::from(failure),
        ProtocolError::NeedsInput(_) => Halt::NeedsInput,
    }
}

/// Marks a full store, so the job pauses for the data folder's disk rather
/// than the download's.
pub(crate) const STORE_FULL: &str = "storing progress";

pub(crate) fn storage_halt(error: StorageError) -> Halt {
    if error.kind != StorageErrorKind::NoSpace {
        return Halt::from(storage_failure(&error));
    }
    if error.operation == STORE_FULL {
        return Halt::DataFolderFull;
    }
    Halt::DiskFull
}

/// A failure on disk: the reason alone as its message, with what went
/// wrong and the file's name, never its folder.
fn storage_failure(error: &StorageError) -> AdapterFailure {
    let failure = AdapterFailure::new(JobErrorKind::Storage, Retry::Fatal, error.message.clone());
    failure.with_storage(StorageFault::from(error))
}

pub(crate) fn state_failure(error: bw_core::ports::StateError) -> Halt {
    app_failure(AppError::from(error))
}

pub(crate) fn app_failure(error: AppError) -> Halt {
    match error {
        AppError::UnknownJob(_) | AppError::NotAllowed { .. } => Halt::Gone,
        AppError::DataFolderFull { .. } => Halt::DataFolderFull,
        AppError::Credentials(failure) => Halt::from(failure),
        other => Halt::from(app_storage_failure(other)),
    }
}

/// A full store still pauses the job; any other error means it moved on.
pub(crate) fn gone(error: AppError) -> Halt {
    match error {
        AppError::DataFolderFull { .. } => Halt::DataFolderFull,
        _ => Halt::Gone,
    }
}

pub(crate) fn invalid_target(error: AppError) -> Halt {
    Halt::from(app_storage_failure(error))
}

/// An engine error that stops the job's disk work; a storage error keeps
/// its kind and file name.
fn app_storage_failure(error: AppError) -> AdapterFailure {
    match error {
        AppError::Storage(error) => storage_failure(&error),
        other => AdapterFailure::new(JobErrorKind::Storage, Retry::Fatal, other.to_string()),
    }
}
