//! Forward-only migrations, run in one transaction at startup
//! (ARCHITECTURE §8.1). Before migrating an existing database, a copy is
//! written to `<db>.pre-<schema>`; the two newest copies are kept.

use std::fs;
use std::path::{Path, PathBuf};

use bw_core::ports::{StateError, StateErrorKind};
use rusqlite::{Connection, OptionalExtension};

use crate::codec::state_error;

mod embedded {
    refinery::embed_migrations!("migrations");
}

const BACKUPS_KEPT: usize = 2;

/// The newest schema this build knows.
pub fn latest_schema() -> u32 {
    let runner = embedded::migrations::runner();
    let latest = runner
        .get_migrations()
        .iter()
        .map(refinery::Migration::version)
        .max();
    u32::try_from(latest.unwrap_or(0)).expect("migration versions are positive")
}

/// The schema a database is at; 0 for a new one.
pub fn current_schema(connection: &Connection) -> Result<u32, StateError> {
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
        return Ok(0);
    }
    let version: Option<i64> = connection
        .query_row("SELECT MAX(version) FROM refinery_schema_history", [], |row| {
            row.get(0)
        })
        .map_err(state_error)?;
    Ok(u32::try_from(version.unwrap_or(0)).unwrap_or(0))
}

/// Brings the database at `path` to [`latest_schema`], refusing newer ones.
pub fn migrate(connection: &mut Connection, path: Option<&Path>) -> Result<(), StateError> {
    let current = current_schema(connection)?;
    let latest = latest_schema();
    if current > latest {
        let message = format!("database schema {current} is newer than this engine's {latest}");
        return Err(StateError::new(StateErrorKind::NewerSchema, message));
    }
    if current == latest {
        return Ok(());
    }
    if let (Some(path), true) = (path, current > 0) {
        back_up(connection, path, current)?;
    }
    embedded::migrations::runner()
        .set_grouped(true)
        .run(connection)
        .map_err(|error| StateError::new(StateErrorKind::Io, format!("migration failed: {error}")))?;
    Ok(())
}

pub fn backup_path(path: &Path, schema: u32) -> PathBuf {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    path.with_file_name(format!("{name}.pre-{schema}"))
}

fn back_up(connection: &Connection, path: &Path, schema: u32) -> Result<(), StateError> {
    let target = backup_path(path, schema);
    let _ = fs::remove_file(&target);
    connection
        .execute("VACUUM INTO ?1", [target.to_string_lossy()])
        .map_err(state_error)?;
    prune_backups(path);
    Ok(())
}

/// Deletes all but the newest [`BACKUPS_KEPT`] backups. Best effort: a
/// leftover backup costs disk space, not correctness.
fn prune_backups(path: &Path) {
    let (Some(dir), Some(name)) = (path.parent(), path.file_name()) else {
        return;
    };
    let prefix = format!("{}.pre-", name.to_string_lossy());
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut backups: Vec<(u32, PathBuf)> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let file_name = entry.file_name().to_string_lossy().into_owned();
            let schema = file_name.strip_prefix(&prefix)?.parse().ok()?;
            Some((schema, entry.path()))
        })
        .collect();
    backups.sort_by_key(|(schema, _)| std::cmp::Reverse(*schema));
    for (_, stale) in backups.into_iter().skip(BACKUPS_KEPT) {
        let _ = fs::remove_file(stale);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
