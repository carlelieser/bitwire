//! A torrent removal's file work, one row a file (schema v28, A-113): its
//! path as the system's own bytes, tagged by their encoding, what the
//! removal does with it, and how far that got.

use std::path::PathBuf;

use bw_core::ids::JobId;
use bw_core::ports::{FileAction, FileState, RemovalFile};
use rusqlite::{Connection, Transaction, params};

use crate::codec::{Column, corrupt};

const PATH: Column = Column::new("removal_work_files", "path", 0);
const ACTION: Column = Column::new("removal_work_files", "action", 1);
const STATE: Column = Column::new("removal_work_files", "state", 2);

/// Writes `files` as the job's rows, in place of any it had.
pub fn put(transaction: &Transaction<'_>, job: JobId, files: &[RemovalFile]) -> rusqlite::Result<usize> {
    delete(transaction, job)?;
    let mut statement = transaction.prepare_cached(
        "INSERT INTO removal_work_files (job_id, ordinal, path, action, state, trash_ref)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
    )?;
    for (ordinal, file) in (0_u32..).zip(files) {
        let (state, trash_ref) = state_columns(&file.state);
        let action = match file.action {
            FileAction::Trash => "trash",
            FileAction::Delete => "delete",
        };
        let row = params![
            job.to_string(),
            ordinal,
            path_bytes(&file.path),
            action,
            state,
            trash_ref
        ];
        statement.execute(row)?;
    }
    Ok(files.len())
}

/// Records how far the work on file `ordinal` of the job got.
pub fn set(
    transaction: &Transaction<'_>,
    job: JobId,
    ordinal: u32,
    state: &FileState,
) -> rusqlite::Result<usize> {
    let (state, trash_ref) = state_columns(state);
    transaction.execute(
        "UPDATE removal_work_files SET state = ?3, trash_ref = ?4 WHERE job_id = ?1 AND ordinal = ?2",
        params![job.to_string(), ordinal, state, trash_ref],
    )
}

pub fn delete(transaction: &Transaction<'_>, job: JobId) -> rusqlite::Result<usize> {
    transaction.execute(
        "DELETE FROM removal_work_files WHERE job_id = ?1",
        [job.to_string()],
    )
}

/// The job's rows, by ordinal.
pub fn of_job(connection: &Connection, job: JobId) -> rusqlite::Result<Vec<RemovalFile>> {
    let mut statement = connection.prepare_cached(
        "SELECT path, action, state, trash_ref FROM removal_work_files WHERE job_id = ?1 ORDER BY ordinal",
    )?;
    let rows = statement.query_map([job.to_string()], |row| {
        let (path, action, state): (Vec<u8>, String, String) = (row.get(0)?, row.get(1)?, row.get(2)?);
        let action = match action.as_str() {
            "trash" => FileAction::Trash,
            "delete" => FileAction::Delete,
            _ => return Err(corrupt(ACTION, Some(job), "it names no file action")),
        };
        let state = match state.as_str() {
            "pending" => FileState::Pending,
            "trashed" => FileState::Trashed(row.get(3)?),
            "deleted" => FileState::Deleted,
            _ => return Err(corrupt(STATE, Some(job), "it names no file state")),
        };
        let path =
            path_of(&path).ok_or_else(|| corrupt(PATH, Some(job), "it is not a path of this system"))?;
        Ok(RemovalFile { path, action, state })
    })?;
    rows.collect()
}

fn state_columns(state: &FileState) -> (&'static str, Option<&str>) {
    match state {
        FileState::Pending => ("pending", None),
        FileState::Trashed(trash_ref) => ("trashed", trash_ref.as_deref()),
        FileState::Deleted => ("deleted", None),
    }
}

/// `path` as the system's own bytes: `u:` and its bytes on Unix, `w:` and
/// its UTF-16 units little-endian on Windows.
fn path_bytes(path: &std::path::Path) -> Vec<u8> {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        [b"u:".as_slice(), path.as_os_str().as_bytes()].concat()
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        let units = path.as_os_str().encode_wide().flat_map(u16::to_le_bytes);
        b"w:".iter().copied().chain(units).collect()
    }
}

/// The path `bytes` hold; none when they are of another system's encoding.
fn path_of(bytes: &[u8]) -> Option<PathBuf> {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        let bytes = bytes.strip_prefix(b"u:")?;
        Some(PathBuf::from(std::ffi::OsStr::from_bytes(bytes)))
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStringExt;
        let bytes = bytes.strip_prefix(b"w:")?;
        let pairs = bytes.chunks_exact(2);
        if !pairs.remainder().is_empty() {
            return None;
        }
        let units: Vec<u16> = pairs.map(|pair| u16::from_le_bytes([pair[0], pair[1]])).collect();
        Some(PathBuf::from(std::ffi::OsString::from_wide(&units)))
    }
}
