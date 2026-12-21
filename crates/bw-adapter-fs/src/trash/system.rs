//! The system's Trash. Windows and freedesktop systems give a file back on
//! request; macOS gives files back only through the Finder, so there a
//! trashed file stays in the Trash.

use std::path::Path;

use bw_core::ports::{StorageError, StorageErrorKind};

#[cfg(any(windows, all(unix, not(target_vendor = "apple"), not(target_os = "android"))))]
pub use restorable::{give_back, take};
#[cfg(target_os = "macos")]
pub use unrestorable::{give_back, take};

#[cfg(any(windows, all(unix, not(target_vendor = "apple"), not(target_os = "android"))))]
mod restorable;
#[cfg(target_os = "macos")]
mod unrestorable;

fn failure(operation: &'static str, path: &Path, error: &trash::Error) -> StorageError {
    StorageError {
        kind: StorageErrorKind::Other,
        operation,
        path: Some(path.to_owned()),
        message: error.to_string(),
    }
}
