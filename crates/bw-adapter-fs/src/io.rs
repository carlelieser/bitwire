//! Positional reads and writes, and mapping I/O errors to storage errors.

use std::fs::File;
use std::io;
use std::path::Path;

use bw_core::ports::{StorageError, StorageErrorKind};

#[cfg(unix)]
pub(crate) fn write_at(file: &File, offset: u64, data: &[u8]) -> io::Result<()> {
    std::os::unix::fs::FileExt::write_all_at(file, data, offset)
}

#[cfg(unix)]
pub(crate) fn read_at(file: &File, offset: u64, buffer: &mut [u8]) -> io::Result<()> {
    std::os::unix::fs::FileExt::read_exact_at(file, buffer, offset)
}

#[cfg(windows)]
pub(crate) fn write_at(file: &File, offset: u64, data: &[u8]) -> io::Result<()> {
    use std::os::windows::fs::FileExt;
    let mut written = 0;
    while written < data.len() {
        let position = offset + written as u64;
        match file.seek_write(&data[written..], position)? {
            0 => return Err(io::ErrorKind::WriteZero.into()),
            count => written += count,
        }
    }
    Ok(())
}

#[cfg(windows)]
pub(crate) fn read_at(file: &File, offset: u64, buffer: &mut [u8]) -> io::Result<()> {
    use std::os::windows::fs::FileExt;
    let mut filled = 0;
    while filled < buffer.len() {
        let position = offset + filled as u64;
        match file.seek_read(&mut buffer[filled..], position)? {
            0 => return Err(io::ErrorKind::UnexpectedEof.into()),
            count => filled += count,
        }
    }
    Ok(())
}

/// A storage error for `operation` on `path`, classified from `error`.
pub(crate) fn storage_error(operation: &'static str, path: &Path, error: &io::Error) -> StorageError {
    let kind = match error.kind() {
        io::ErrorKind::StorageFull => StorageErrorKind::NoSpace,
        io::ErrorKind::PermissionDenied => StorageErrorKind::PermissionDenied,
        io::ErrorKind::NotFound => StorageErrorKind::NotFound,
        io::ErrorKind::AlreadyExists => StorageErrorKind::AlreadyExists,
        _ => StorageErrorKind::Other,
    };
    StorageError {
        kind,
        operation,
        path: Some(path.to_owned()),
        message: error.to_string(),
    }
}

/// The error for a handle this storage never issued or already released.
pub(crate) fn unknown_part(operation: &'static str) -> StorageError {
    StorageError {
        kind: StorageErrorKind::UnknownPart,
        operation,
        path: None,
        message: "no open part has this handle".to_owned(),
    }
}

/// Runs blocking file work off the async runtime.
pub(crate) async fn blocking<T, Work>(operation: &'static str, work: Work) -> Result<T, StorageError>
where
    T: Send + 'static,
    Work: FnOnce() -> Result<T, StorageError> + Send + 'static,
{
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|error| StorageError {
            kind: StorageErrorKind::Other,
            operation,
            path: None,
            message: format!("file task did not finish: {error}"),
        })?
}
