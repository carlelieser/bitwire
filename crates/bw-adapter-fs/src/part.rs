//! Opening and reading part files.

use std::ffi::OsString;
use std::fs::OpenOptions;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use bw_core::ports::{Preallocate, StorageError, StorageErrorKind};
use bytes::Bytes;

use crate::allocate;
use crate::io::{self, storage_error};
use crate::parts::OpenPart;
use crate::writer::Queue;
use bw_core::path::PART_EXTENSION;

/// `<target>.bwpart`, in the target's directory.
pub(crate) fn part_path(target: &Path) -> PathBuf {
    let mut name = OsString::from(target.file_name().unwrap_or_default());
    name.push(".");
    name.push(PART_EXTENSION);
    target.with_file_name(name)
}

/// Opens or creates the part file without truncating it, so a resumed job
/// keeps the bytes it already has. Creates a missing download folder.
pub(crate) fn open_part(
    target: &Path,
    size: Option<u64>,
    preallocate: Preallocate,
) -> Result<OpenPart, StorageError> {
    let path = part_path(target);
    let failed = |error: std::io::Error| storage_error("prepare", &path, &error);
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(failed)?;
    }
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&path)
        .map_err(failed)?;
    if let Some(size) = size {
        allocate::reserve(&file, size, preallocate).map_err(failed)?;
    }
    Ok(OpenPart {
        target: target.to_owned(),
        queue: Arc::new(Queue::new(path, file)),
        is_finished: false,
    })
}

pub(crate) fn read_range(part: &Queue, range: Range<u64>) -> Result<Bytes, StorageError> {
    let length = usize::try_from(range.end.saturating_sub(range.start)).map_err(|_| StorageError {
        kind: StorageErrorKind::Other,
        operation: "read_at",
        path: Some(part.path.clone()),
        message: format!("range {range:?} does not fit in memory"),
    })?;
    let mut buffer = vec![0; length];
    io::read_at(&part.file, range.start, &mut buffer)
        .map_err(|error| storage_error("read_at", &part.path, &error))?;
    Ok(Bytes::from(buffer))
}

/// The length of the part file at `part`; `None` when there is none.
pub(crate) fn part_size(part: &Path) -> Result<Option<u64>, StorageError> {
    match std::fs::symlink_metadata(part) {
        Ok(metadata) if metadata.is_file() => Ok(Some(metadata.len())),
        // A link at the part's name is no part, but something is there that
        // an open beneath its folder refuses (A-70).
        Ok(metadata) if metadata.file_type().is_symlink() => Ok(Some(0)),
        Ok(_) => Ok(None),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(storage_error("part_size", part, &error)),
    }
}

/// The refusal of a second open part for one target.
pub(crate) fn already_open(operation: &'static str, target: &Path) -> StorageError {
    StorageError {
        kind: StorageErrorKind::AlreadyExists,
        operation,
        path: Some(part_path(target)),
        message: "another open part already writes to this target".to_owned(),
    }
}
