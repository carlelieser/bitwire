//! Before migrating an existing database, a copy scrubbed of private
//! downloads is written to `<db>.pre-<schema>`.

use std::fs;
use std::path::{Path, PathBuf};

use bw_core::ports::{StateError, StateErrorKind};
use rusqlite::{Connection, OptionalExtension};

use crate::codec::state_error;
#[path = "scrub.rs"]
mod scrub;

mod embedded {
    refinery::embed_migrations!("migrations");
}

const BACKUPS_KEPT: usize = 2;

pub fn latest_schema() -> u32 {
    let versions = embedded_versions();
    u32::try_from(versions.last().copied().unwrap_or(0)).expect("migration versions are positive")
}

fn embedded_versions() -> Vec<i64> {
    let runner = embedded::migrations::runner();
    let mut versions: Vec<i64> = runner
        .get_migrations()
        .iter()
        .map(|migration| i64::from(migration.version()))
        .collect();
    versions.sort_unstable();
    versions
}

pub fn current_schema(connection: &Connection) -> Result<u32, StateError> {
    let versions = applied_versions(connection)?;
    Ok(versions
        .last()
        .map_or(0, |&version| u32::try_from(version).unwrap_or(0)))
}

fn applied_versions(connection: &Connection) -> Result<Vec<i64>, StateError> {
    let has_history: bool = connection
        .query_row(
            "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'refinery_schema_history'",
            [],
            |_| Ok(true),
        )
        .optional()
        .map_err(state_error)?
        .unwrap_or(false);
    if !has_history {
        return Ok(Vec::new());
    }
    let mut statement = connection
        .prepare("SELECT version FROM refinery_schema_history ORDER BY version")
        .map_err(state_error)?;
    let rows = statement.query_map([], |row| row.get(0)).map_err(state_error)?;
    rows.collect::<Result<_, _>>().map_err(state_error)
}

fn is_contiguous(versions: &[i64]) -> bool {
    versions
        .iter()
        .zip(1..)
        .all(|(&version, expected)| version == expected)
}

/// The runner applies only versions above the newest applied, so a
/// migration numbered below one already applied would be skipped silently.
fn checked_schemas(connection: &Connection) -> Result<(u32, u32), StateError> {
    let embedded = embedded_versions();
    if !is_contiguous(&embedded) {
        let message = format!("this engine's migrations skip a version: {embedded:?}");
        return Err(StateError::new(StateErrorKind::SchemaGap, message));
    }
    let latest = latest_schema();
    let current = current_schema(connection)?;
    if current > latest {
        let message = format!("database schema {current} is newer than this engine's {latest}");
        return Err(StateError::new(StateErrorKind::NewerSchema, message));
    }
    let applied = applied_versions(connection)?;
    if !is_contiguous(&applied) {
        let message = format!("database schema history skips a version: {applied:?}");
        return Err(StateError::new(StateErrorKind::SchemaGap, message));
    }
    Ok((current, latest))
}

pub fn migrate(connection: &mut Connection, path: Option<&Path>) -> Result<(), StateError> {
    if let Some(path) = path {
        scrub::remove_leftovers(path)?;
    }
    let (current, latest) = checked_schemas(connection)?;
    if current == latest {
        return Ok(());
    }
    if let (Some(path), true) = (path, current > 0) {
        back_up(connection, path, current)?;
    }
    embedded::migrations::runner()
        .set_grouped(true)
        .run(connection)
        .map_err(|error| {
            StateError::new(
                StateErrorKind::MigrationFailed,
                format!("migration failed: {error}"),
            )
        })?;
    Ok(())
}

/// Copies the newest pre-migration backup over `path`, dropping side files.
pub fn restore_backup(path: &Path) -> Result<(), StateError> {
    let (_, backup) = backups(path)
        .map_err(|error| {
            StateError::new(
                StateErrorKind::Io,
                format!("listing the pre-migration backups failed: {error}"),
            )
        })?
        .into_iter()
        .next()
        .ok_or_else(|| StateError::new(StateErrorKind::Io, "no pre-migration backup exists"))?;
    fs::copy(&backup, path).map_err(|error| {
        StateError::new(
            StateErrorKind::Io,
            format!("restoring the backup {} failed: {error}", backup.display()),
        )
    })?;
    for suffix in ["-wal", "-shm", "-journal"] {
        let mut side = path.as_os_str().to_owned();
        side.push(suffix);
        match fs::remove_file(PathBuf::from(side)) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                return Err(StateError::new(
                    StateErrorKind::Io,
                    format!("removing the database side file failed: {error}"),
                ));
            }
        }
    }
    Ok(())
}

pub fn backup_path(path: &Path, schema: u32) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".pre-{schema}"));
    path.with_file_name(name)
}

/// A lossy copy of a path that is not valid Unicode would name another
/// file. The engine refuses such a data folder at start; this is the
/// store's own guard.
pub fn sql_path(path: &Path) -> Result<&str, StateError> {
    path.to_str().ok_or_else(|| {
        StateError::new(
            StateErrorKind::Io,
            "a database path is not valid Unicode".to_owned(),
        )
    })
}

pub(crate) fn back_up(connection: &Connection, path: &Path, schema: u32) -> Result<(), StateError> {
    sql_path(path)?;
    let copy = scrub::copy_path(path, schema);
    scrub::write_copy(connection, &copy)?;
    scrub::scrub(&copy)?;
    scrub::seal(&copy, &backup_path(path, schema))?;
    prune_backups(path);
    Ok(())
}

/// Best effort: a leftover backup costs disk space, not correctness.
fn prune_backups(path: &Path) {
    let Ok(backups) = backups(path) else {
        return;
    };
    for (_, stale) in backups.into_iter().skip(BACKUPS_KEPT) {
        let _ = fs::remove_file(stale);
    }
}

pub fn backups(path: &Path) -> std::io::Result<Vec<(u32, PathBuf)>> {
    let (Some(dir), Some(name)) = (path.parent(), path.file_name().and_then(|name| name.to_str())) else {
        return Ok(Vec::new());
    };
    let prefix = format!("{name}.pre-");
    let mut backups: Vec<(u32, PathBuf)> = fs::read_dir(dir)?
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let file_name = entry.file_name().into_string().ok()?;
            let schema = file_name.strip_prefix(&prefix)?.parse().ok()?;
            Some((schema, entry.path()))
        })
        .collect();
    backups.sort_by_key(|(schema, _)| std::cmp::Reverse(*schema));
    Ok(backups)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_migrations_are_numbered_one_to_the_latest_without_a_gap() {
        let expected: Vec<i64> = (1..=i64::from(latest_schema())).collect();

        assert_eq!(embedded_versions(), expected);
    }

    #[test]
    fn restore_backup_copies_the_newest_backup_over_the_database() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("bitwire.db");
        fs::write(&path, b"corrupt").expect("write database");
        fs::write(backup_path(&path, 2), b"old").expect("write old backup");
        fs::write(backup_path(&path, 5), b"newest").expect("write newest backup");
        fs::write(dir.path().join("bitwire.db-wal"), b"wal").expect("write side file");

        restore_backup(&path).expect("restore");

        assert_eq!(fs::read(&path).expect("read database"), b"newest");
        assert!(
            !dir.path().join("bitwire.db-wal").exists(),
            "side file left behind"
        );
    }

    #[test]
    fn restore_backup_without_a_backup_fails() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("bitwire.db");
        assert!(restore_backup(&path).is_err());
    }

    #[test]
    fn backups_are_named_after_the_schema_they_hold() {
        let path = Path::new("/data/bitwire.db");

        assert_eq!(backup_path(path, 3), Path::new("/data/bitwire.db.pre-3"));
    }

    #[test]
    fn only_the_two_newest_backups_are_kept() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("bitwire.db");
        for schema in [1, 2, 3, 10] {
            fs::write(backup_path(&path, schema), b"backup").expect("write backup");
        }
        fs::write(dir.path().join("bitwire.db.pre-x"), b"not a backup").expect("write");

        prune_backups(&path);

        let kept = |schema| backup_path(&path, schema).exists();
        assert_eq!([kept(1), kept(2), kept(3), kept(10)], [false, false, true, true]);
        assert!(dir.path().join("bitwire.db.pre-x").exists());
    }

    /// A lossy copy of the path would write the copy under another name than
    /// the database's.
    #[cfg(unix)]
    #[test]
    fn a_database_path_that_is_not_utf8_is_refused_and_nothing_is_written() {
        use std::os::unix::ffi::OsStrExt;
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join(std::ffi::OsStr::from_bytes(b"bitwire-\xff.db"));
        let connection = Connection::open_in_memory().expect("a database");

        let backed_up = back_up(&connection, &path, 1);

        let written: Vec<_> = fs::read_dir(dir.path()).expect("read").collect();
        assert!(backed_up.is_err(), "backed up under a lossy name: {written:?}");
        assert!(written.is_empty(), "wrote {written:?}");
    }
}
