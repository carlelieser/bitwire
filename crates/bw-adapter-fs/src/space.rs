//! How much room the volume under a folder has left, and what to call it.

use std::path::Path;

use bw_core::ports::{FreeSpace, StorageError, StorageErrorKind};

use crate::io::storage_error;

#[cfg(any(test, windows))]
mod drives;
#[cfg(not(any(windows, target_os = "macos")))]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(any(test, not(any(windows, target_os = "macos"))))]
mod mounts;
#[cfg(windows)]
mod windows;

#[cfg(not(any(windows, target_os = "macos")))]
use linux::volume_name;
#[cfg(target_os = "macos")]
use macos::volume_name;
#[cfg(windows)]
use windows::volume_name;

pub fn of(folder: &Path) -> Result<FreeSpace, StorageError> {
    let failed = |error: std::io::Error| storage_error("free_space", folder, &error);
    let canonical = folder.canonicalize().map_err(failed)?;
    if !canonical.is_dir() {
        return Err(StorageError {
            kind: StorageErrorKind::NotFound,
            operation: "free_space",
            path: Some(folder.to_owned()),
            message: "not a folder".to_owned(),
        });
    }
    let available_bytes = fs4::available_space(&canonical).map_err(failed)?;
    Ok(FreeSpace {
        volume: volume_name(&canonical),
        available_bytes,
    })
}
