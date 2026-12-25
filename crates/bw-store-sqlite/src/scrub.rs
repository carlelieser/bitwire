//! The copy is scrubbed as `<db>.scrub-<schema>` and only then renamed
//! `<db>.pre-<schema>`, so no unscrubbed copy ever holds the backup's name.
//! A copy that cannot be scrubbed is deleted and the migration refused.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use bw_core::ports::{StateError, StateErrorKind};
use rusqlite::{Connection, OpenFlags};

use crate::codec::state_error;
use crate::{kept_options, search_index};

const SIDE_FILES: [&str; 3] = ["-wal", "-shm", "-journal"];

pub(crate) fn copy_path(path: &Path, schema: u32) -> PathBuf {
    let prefix = copy_prefix(path).unwrap_or_default();
    path.with_file_name(format!("{prefix}{schema}"))
}

/// A database name that is not valid Unicode is never backed up.
fn copy_prefix(path: &Path) -> Option<String> {
    let name = path.file_name()?.to_str()?;
    Some(format!("{name}.scrub-"))
}

pub(crate) fn remove_leftovers(path: &Path) -> Result<(), StateError> {
    let (Some(folder), Some(prefix)) = (path.parent(), copy_prefix(path)) else {
        return Ok(());
    };
    let entries = match fs::read_dir(folder_or_here(folder)) {
        Ok(entries) => entries,
        // No folder, no copy: the open itself reports the missing folder.
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => {
            return Err(io_error(
                "list the data folder for unscrubbed copies",
                folder,
                error,
            ));
        }
    };
    for entry in entries {
        let entry = entry.map_err(|error| io_error("list the data folder", folder, error))?;
        let is_copy = entry
            .file_name()
            .to_str()
            .is_some_and(|name| name.starts_with(&prefix));
        if is_copy {
            let leftover = entry.path();
            fs::remove_file(&leftover)
                .map_err(|error| io_error("delete an unscrubbed copy", &leftover, error))?;
        }
    }
    Ok(())
}

pub(crate) fn write_copy(connection: &Connection, copy: &Path) -> Result<(), StateError> {
    remove_with_side_files(copy)?;
    let written = connection.execute("VACUUM INTO ?1", [super::sql_path(copy)?]);
    let Err(error) = written else {
        return Ok(());
    };
    // A copy cut off part way, a full disk say, leaves no partial file.
    Err(joined(state_error(error), remove_with_side_files(copy)))
}

/// The failure to delete is named after the first, so it never hides it.
fn joined(mut failed: StateError, removed: Result<(), StateError>) -> StateError {
    if let Err(removal) = removed {
        failed.message = format!("{}; {}", failed.message, removal.message);
    }
    failed
}

pub(crate) fn scrub(copy: &Path) -> Result<(), StateError> {
    let scrubbed = delete_private(copy).map_err(state_error);
    let Err(error) = scrubbed.and_then(|()| remove_side_files(copy)) else {
        return Ok(());
    };
    let removed = remove_with_side_files(copy).err();
    let also = removed.map(|failure| format!("; {failure}")).unwrap_or_default();
    let shown = copy.to_str().unwrap_or("a path that is not valid Unicode");
    let message = format!(
        "the backup {shown} could not be scrubbed of private downloads, so the database is not migrated: {error}{also}"
    );
    Err(StateError::new(StateErrorKind::Io, message))
}

fn delete_private(copy: &Path) -> rusqlite::Result<()> {
    // Never created here: a copy that is missing fails, and the migration with
    // it.
    let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let connection = Connection::open_with_flags(copy, flags)?;
    connection.query_row("PRAGMA journal_mode = DELETE", [], |_| Ok(()))?;
    connection.execute_batch("PRAGMA secure_delete = ON; PRAGMA foreign_keys = ON;")?;
    search_index::register(&connection)?;
    kept_options::register(&connection)?;
    if has_private_marker(&connection)? {
        // Every table keyed by job id goes with the row.
        connection.execute("DELETE FROM jobs WHERE private_download <> 0", [])?;
        search_index::merge(&connection)?;
        connection.execute_batch("VACUUM")?;
    }
    connection.close().map_err(|(_, error)| error)
}

/// A schema from before the marker holds no private jobs.
fn has_private_marker(connection: &Connection) -> rusqlite::Result<bool> {
    let sql = "SELECT count(*) FROM pragma_table_info('jobs') WHERE name = 'private_download'";
    connection
        .query_row(sql, [], |row| row.get::<_, i64>(0))
        .map(|count| count > 0)
}

/// Durably: the copy reaches the disk before the rename, and the rename
/// before this returns.
pub(crate) fn seal(copy: &Path, target: &Path) -> Result<(), StateError> {
    let synced = fs::File::open(copy).and_then(|file| file.sync_all());
    synced.map_err(|error| io_error("write the backup to disk", copy, error))?;
    fs::rename(copy, target).map_err(|error| io_error("name the backup", target, error))?;
    sync_folder(target).map_err(|error| io_error("write the backup's name to disk", target, error))
}

#[cfg(unix)]
fn sync_folder(file: &Path) -> io::Result<()> {
    let folder = file.parent().map_or(Path::new("."), folder_or_here);
    fs::File::open(folder)?.sync_all()
}

/// Windows has no handle on a folder to sync; its rename is journaled.
#[cfg(not(unix))]
fn sync_folder(_: &Path) -> io::Result<()> {
    Ok(())
}

fn folder_or_here(folder: &Path) -> &Path {
    if folder.as_os_str().is_empty() {
        Path::new(".")
    } else {
        folder
    }
}

fn side_file(copy: &Path, suffix: &str) -> PathBuf {
    let mut name = copy.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

fn remove_side_files(copy: &Path) -> Result<(), StateError> {
    SIDE_FILES
        .iter()
        .try_for_each(|suffix| remove_if_there(&side_file(copy, suffix)))
}

fn remove_with_side_files(copy: &Path) -> Result<(), StateError> {
    remove_if_there(copy)?;
    remove_side_files(copy)
}

fn remove_if_there(file: &Path) -> Result<(), StateError> {
    match fs::remove_file(file) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(io_error("delete", file, error)),
        _ => Ok(()),
    }
}

fn io_error(operation: &str, path: &Path, error: io::Error) -> StateError {
    let shown = path.to_str().unwrap_or("a path that is not valid Unicode");
    let message = format!("could not {operation} {shown}: {error}");
    StateError::new(StateErrorKind::Io, message)
}

#[cfg(test)]
#[path = "scrub_tests.rs"]
mod scrub_tests;
