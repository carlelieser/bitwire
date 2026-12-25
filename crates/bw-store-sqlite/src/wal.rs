//! Old pages are kept out of the store's files, as they may hold erased
//! secrets.

use std::time::Duration;

use bw_core::ports::{Checkpoint, StorageErrorKind};
use rusqlite::{Connection, ErrorCode, ffi};

pub fn truncate_wal(connection: &Connection) -> rusqlite::Result<()> {
    truncate_wal_of(connection, "main")
}

/// A checkpoint that cannot finish, as while another connection reads the
/// log's frames, is an error, never ignored. A database with no log has
/// nothing to copy, and that is no error.
pub fn truncate_wal_of(connection: &Connection, schema: &str) -> rusqlite::Result<()> {
    let (busy, log, copied) = checkpoint_once(connection, schema)?;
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

/// Never waits on a lock, as one that waits for a reader would hold up the
/// engine. The connection's busy timeout is restored on every path.
fn checkpoint_once(connection: &Connection, schema: &str) -> rusqlite::Result<(i64, i64, i64)> {
    let waits: u32 = connection.query_row("PRAGMA busy_timeout", [], |row| row.get(0))?;
    connection.busy_timeout(Duration::ZERO)?;
    #[cfg(test)]
    seen::record(connection);
    let sql = format!("PRAGMA {schema}.wal_checkpoint(TRUNCATE)");
    let counted = connection.query_row(&sql, [], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)));
    let restored = connection.busy_timeout(Duration::from_millis(u64::from(waits)));
    let counted = counted?;
    restored.map(|()| counted)
}

#[cfg(test)]
pub mod seen {
    use std::cell::RefCell;

    use rusqlite::Connection;

    thread_local! {
        static WAITS: RefCell<Vec<i64>> = const { RefCell::new(Vec::new()) };
    }

    pub(super) fn record(connection: &Connection) {
        let wait = connection
            .query_row("PRAGMA busy_timeout", [], |row| row.get(0))
            .expect("the busy timeout");
        WAITS.with_borrow_mut(|waits| waits.push(wait));
    }

    pub fn waits() -> Vec<i64> {
        WAITS.with_borrow(Clone::clone)
    }
}

/// A checkpoint that cannot finish does not fail the open: a scrub owed
/// stays owed, and the engine tries it again. Any other error does.
pub fn truncate_wal_at_open(connection: &Connection) -> rusqlite::Result<()> {
    match truncate_wal(connection) {
        Err(error) if is_unfinished(&error) => Ok(()),
        checkpointed => checkpointed,
    }
}

fn is_unfinished(error: &rusqlite::Error) -> bool {
    error.sqlite_error_code() == Some(ErrorCode::DatabaseBusy)
}

/// A fault is named by its kind alone, with no path and no SQL.
pub fn outcome(checkpointed: rusqlite::Result<()>) -> Checkpoint {
    match checkpointed {
        Ok(()) => Checkpoint::Done,
        Err(error) if is_unfinished(&error) => Checkpoint::Busy,
        Err(error) => Checkpoint::Failed(fault_kind(&error)),
    }
}

fn fault_kind(error: &rusqlite::Error) -> StorageErrorKind {
    match error.sqlite_error_code() {
        Some(ErrorCode::DiskFull) => StorageErrorKind::NoSpace,
        Some(ErrorCode::SystemIoFailure) => StorageErrorKind::Io,
        Some(ErrorCode::PermissionDenied | ErrorCode::ReadOnly) => StorageErrorKind::PermissionDenied,
        _ => StorageErrorKind::Other,
    }
}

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

    /// The writer never waits on a lock, so a held checkpoint answers at once.
    struct Shared {
        _folder: tempfile::TempDir,
        writer: Connection,
        reader: Connection,
    }

    impl Shared {
        fn new() -> Self {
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
            Self {
                _folder: folder,
                writer,
                reader,
            }
        }

        fn write(&self) {
            self.writer
                .execute("INSERT INTO rows VALUES (2)", [])
                .expect("write");
        }

        fn read(&self) {
            self.reader
                .execute_batch("BEGIN; SELECT value FROM rows;")
                .expect("read");
        }

        fn frames(&self) -> (i64, i64) {
            let sql = "PRAGMA wal_checkpoint(PASSIVE)";
            let frames = |row: &rusqlite::Row<'_>| Ok((row.get(1)?, row.get(2)?));
            self.writer.query_row(sql, [], frames).expect("frames")
        }
    }

    #[test]
    fn a_checkpoint_a_reader_holds_back_is_an_error() {
        let shared = Shared::new();
        shared.read();
        shared.write();

        assert!(truncate_wal(&shared.writer).is_err(), "a held checkpoint passes");
        shared.reader.execute_batch("COMMIT;").expect("end the read");
        truncate_wal(&shared.writer).expect("an unheld checkpoint");
    }

    #[test]
    fn an_open_empties_a_log_nothing_holds() {
        let shared = Shared::new();
        shared.write();

        truncate_wal_at_open(&shared.writer).expect("the open's checkpoint");

        assert_eq!(shared.frames(), (0, 0));
    }

    #[test]
    fn an_open_goes_on_when_a_reader_holds_the_log_back() {
        let shared = Shared::new();
        shared.read();
        shared.write();

        let opened = truncate_wal_at_open(&shared.writer);

        assert!(opened.is_ok(), "{opened:?}");
        let (log, copied) = shared.frames();
        assert!(copied < log, "{copied} of {log} frames copied");
    }

    #[test]
    fn an_open_goes_on_when_a_reader_keeps_a_copied_log_from_being_emptied() {
        let shared = Shared::new();
        shared.write();
        shared.read();

        let opened = truncate_wal_at_open(&shared.writer);

        assert!(opened.is_ok(), "{opened:?}");
        let (log, copied) = shared.frames();
        assert!(log > 0, "the log was emptied");
        assert_eq!(copied, log);
    }

    /// The connection itself reading is a failure other than busy.
    #[test]
    fn an_open_fails_when_its_checkpoint_fails_other_than_busy() {
        let shared = Shared::new();
        shared.write();
        shared
            .writer
            .execute_batch("BEGIN; SELECT value FROM rows;")
            .expect("read");

        let opened = truncate_wal_at_open(&shared.writer);

        let code = opened.expect_err("the open went on").sqlite_error_code();
        assert_eq!(code, Some(ErrorCode::DatabaseLocked));
    }
}
