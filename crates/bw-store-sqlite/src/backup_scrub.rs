//! A copy taken before a migration holds a stored link's login in plain
//! text until the move reaches it (A-164). Each kept copy is attached to
//! the live connection; every job of the copy whose link holds a login
//! while the live job's does not loses the user name and password from its
//! link and takes the live job's request context and its revision, so a
//! restored copy still signs in. A replaced sign-in is scrubbed like a
//! moved one: the copy's sealed context, which the live store holds in
//! another form, takes the live row, key id and all, and its revision, so
//! a restored copy gets the current sign-in (#622). A sealed request
//! context the live store no longer holds, as a removed job's or a cleared
//! sign-in's, is deleted from the copy (#551, #607). The copy is written
//! through its own log, which is then emptied, rebuilt without free pages,
//! and emptied again; it is never deleted, being the way back.

use std::path::Path;

use bw_core::locator::Locator;
use rusqlite::{Connection, OptionalExtension, Transaction, ffi, params};

use crate::{migrate, wal};

/// Scrubs each kept copy of the database at `path`.
pub fn scrub(connection: &mut Connection, path: &Path) -> rusqlite::Result<()> {
    let backups = migrate::backups(path).map_err(|error| {
        let message = format!("listing the copies taken before migrations failed: {error}");
        rusqlite::Error::SqliteFailure(ffi::Error::new(ffi::SQLITE_IOERR), Some(message))
    })?;
    for (_, backup) in backups {
        let named = migrate::sql_path(&backup).map_err(|error| {
            rusqlite::Error::SqliteFailure(ffi::Error::new(ffi::SQLITE_CANTOPEN), Some(error.to_string()))
        })?;
        connection.execute("ATTACH DATABASE ?1 AS backup", [named])?;
        let scrubbed = scrub_attached(connection);
        let detached = connection.execute_batch("DETACH DATABASE backup");
        scrubbed.and(detached)?;
    }
    Ok(())
}

fn scrub_attached(connection: &mut Connection) -> rusqlite::Result<()> {
    let mode: String = connection.query_row("PRAGMA backup.journal_mode", [], |row| row.get(0))?;
    connection.execute_batch("PRAGMA backup.secure_delete = ON; PRAGMA backup.journal_mode = WAL;")?;
    let transaction = connection.transaction()?;
    let has_revision = has_revision(&transaction)?;
    for (job, input) in moved(&transaction)? {
        rewrite(&transaction, &job, &input, has_revision)?;
    }
    for job in replaced(&transaction)? {
        take_live_context(&transaction, &job, has_revision)?;
    }
    transaction.execute(
        "DELETE FROM backup.request_ctx
         WHERE job_id NOT IN (SELECT job_id FROM main.request_ctx)",
        [],
    )?;
    transaction.execute("INSERT INTO backup.jobs_fts (jobs_fts) VALUES ('optimize')", [])?;
    transaction.commit()?;
    wal::truncate_wal_of(connection, "backup")?;
    connection.execute_batch("VACUUM backup")?;
    wal::truncate_wal_of(connection, "backup")?;
    let restored = if mode.eq_ignore_ascii_case("wal") {
        "WAL"
    } else {
        "DELETE"
    };
    connection.execute_batch(&format!("PRAGMA backup.journal_mode = {restored}"))
}

/// Whether the copy's schema stores a context revision (schema 13 on).
fn has_revision(transaction: &Transaction<'_>) -> rusqlite::Result<bool> {
    let sql = "SELECT 1 FROM pragma_table_info('jobs', 'backup') WHERE name = 'context_revision'";
    let found: Option<i64> = transaction.query_row(sql, [], |row| row.get(0)).optional()?;
    Ok(found.is_some())
}

/// Each job of the copy whose link holds a login that the live job's link
/// no longer holds, with the copy's link.
fn moved(transaction: &Transaction<'_>) -> rusqlite::Result<Vec<(String, Locator)>> {
    let mut statement = transaction.prepare(
        "SELECT copy.id, copy.input, live.input
         FROM backup.jobs AS copy JOIN main.jobs AS live ON live.id = copy.id",
    )?;
    let rows = statement.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
        ))
    })?;
    let holds = |text: &str| Locator::parse(text).is_ok_and(|link| link.has_login());
    let mut moved = Vec::new();
    for row in rows {
        let (job, copy, live) = row?;
        if let Ok(link) = Locator::parse(&copy)
            && link.has_login()
            && !holds(&live)
        {
            moved.push((job, link));
        }
    }
    Ok(moved)
}

fn rewrite(
    transaction: &Transaction<'_>,
    job: &str,
    input: &Locator,
    has_revision: bool,
) -> rusqlite::Result<()> {
    let bare = input.without_login().to_string();
    transaction.execute(
        "UPDATE backup.jobs SET input = ?1 WHERE id = ?2",
        params![bare, job],
    )?;
    take_live_context(transaction, job, has_revision)
}

/// Each job whose sealed context the copy holds in another form than the
/// live store does, as after its sign-in was replaced.
fn replaced(transaction: &Transaction<'_>) -> rusqlite::Result<Vec<String>> {
    let mut statement = transaction.prepare(
        "SELECT copy.job_id
         FROM backup.request_ctx AS copy JOIN main.request_ctx AS live ON live.job_id = copy.job_id
         WHERE copy.nonce IS NOT live.nonce OR copy.ciphertext IS NOT live.ciphertext",
    )?;
    let rows = statement.query_map([], |row| row.get::<_, String>(0))?;
    rows.collect()
}

/// Puts the live job's sealed context, and its revision where the copy
/// stores one, in the copy's place.
fn take_live_context(transaction: &Transaction<'_>, job: &str, has_revision: bool) -> rusqlite::Result<()> {
    if has_revision {
        transaction.execute(
            "UPDATE backup.jobs SET context_revision =
                 (SELECT context_revision FROM main.jobs WHERE id = ?1)
             WHERE id = ?1",
            [job],
        )?;
    }
    transaction.execute("DELETE FROM backup.request_ctx WHERE job_id = ?1", [job])?;
    transaction.execute(
        "INSERT INTO backup.request_ctx (job_id, nonce, ciphertext)
         SELECT job_id, nonce, ciphertext FROM main.request_ctx WHERE job_id = ?1",
        [job],
    )?;
    Ok(())
}
