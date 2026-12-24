//! The copy written before a migration holds no private download.

use std::fs;
use std::path::{Path, PathBuf};

use bw_core::ports::StateError;
use rusqlite::Connection;

use crate::codec::state_error;

/// Where the copy of the database at `path` is scrubbed before it becomes
/// the backup of `schema`.
pub(crate) fn copy_path(path: &Path, schema: u32) -> PathBuf {
    let name = path.file_name().map(|name| name.to_string_lossy().into_owned());
    path.with_file_name(format!("{}.scrub-{schema}", name.unwrap_or_default()))
}

/// Writes the copy of the database `connection` has open to `copy`.
pub(crate) fn write_copy(connection: &Connection, copy: &Path) -> Result<(), StateError> {
    let _ = fs::remove_file(copy);
    connection
        .execute("VACUUM INTO ?1", [copy.to_string_lossy()])
        .map_err(state_error)?;
    Ok(())
}
