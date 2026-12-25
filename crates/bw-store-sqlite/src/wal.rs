//! Keeping old pages out of the store's files: the write-ahead log emptied
//! into the database, and the database rebuilt without free pages.

use rusqlite::{Connection, ffi};

/// Copies the WAL into the database and empties it.
pub fn truncate_wal(connection: &Connection) -> rusqlite::Result<()> {
    truncate_wal_of(connection, "main")
}

/// Copies the WAL of `schema`, the main database or one attached, into it
/// and empties it. A checkpoint that cannot finish, as while another
/// connection reads the log's frames, is an error, never ignored (A-164).
/// A database with no log has nothing to copy, and that is no error.
pub fn truncate_wal_of(connection: &Connection, schema: &str) -> rusqlite::Result<()> {
    let sql = format!("PRAGMA {schema}.wal_checkpoint(TRUNCATE)");
    let (busy, log, copied): (i64, i64, i64) =
        connection.query_row(&sql, [], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?;
    if busy == 0 && log == copied {
        return Ok(());
    }
    let message = format!(
        "the {schema} database's write-ahead log was not emptied: {copied} of {log} frames copied, busy {busy}"
    );
    Err(rusqlite::Error::SqliteFailure(
        ffi::Error::new(ffi::SQLITE_BUSY),
        Some(message),
    ))
}

/// Merges the search index so deleted words leave it, rebuilds the file
/// without free pages, and empties the write-ahead log.
pub fn purge(connection: &mut Connection) -> rusqlite::Result<()> {
    connection.execute_batch(
        "INSERT INTO jobs_fts (jobs_fts) VALUES ('optimize');
         VACUUM;",
    )?;
    truncate_wal(connection)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A second connection that keeps a read open on the log's frames
    /// holds the checkpoint back; with no busy wait, it answers at once.
    #[test]
    fn a_checkpoint_a_reader_holds_back_is_an_error() {
        let folder = tempfile::tempdir().expect("folder");
        let path = folder.path().join("held.db");
        let writer = Connection::open(&path).expect("open");
        writer
            .execute_batch(
                "PRAGMA journal_mode = WAL; PRAGMA busy_timeout = 0;
                 CREATE TABLE rows (value); INSERT INTO rows VALUES (1);",
            )
            .expect("write");
        let reader = Connection::open(&path).expect("open");
        reader
            .execute_batch("BEGIN; SELECT value FROM rows;")
            .expect("read");
        writer.execute("INSERT INTO rows VALUES (2)", []).expect("write");

        assert!(truncate_wal(&writer).is_err(), "a held checkpoint passes");
        reader.execute_batch("COMMIT;").expect("end the read");
        truncate_wal(&writer).expect("an unheld checkpoint");
    }
}
