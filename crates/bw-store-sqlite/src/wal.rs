//! Keeping old pages out of the store's files: the write-ahead log emptied
//! into the database, and the database rebuilt without free pages.

use rusqlite::Connection;

/// Copies the WAL into the database and empties it.
pub fn truncate_wal(connection: &Connection) -> rusqlite::Result<()> {
    connection.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))
}

/// Merges the search index so deleted words leave it, rebuilds the file
/// without free pages, and empties the write-ahead log.
pub fn purge(connection: &mut Connection) -> rusqlite::Result<()> {
    connection.execute_batch(
        "INSERT INTO jobs_fts (jobs_fts) VALUES ('optimize');
         VACUUM;
         PRAGMA wal_checkpoint(TRUNCATE);",
    )
}
