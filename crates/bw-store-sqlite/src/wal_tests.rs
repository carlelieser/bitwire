//! Every TRUNCATE checkpoint makes one attempt that never waits on a
//! lock, so a reader holding the log back answers it at once as busy; the
//! store's other statements keep their 5 s busy timeout (#651).

use bw_core::ports::{Checkpoint, StateWrite};
use rusqlite::Connection;

use crate::scrub_mark_tests::{JOB, sealed_job};
use crate::{SqliteStore, backup_scrub, migrate, queries, wal};

const ORDINARY_WAIT: i64 = 5_000;

fn busy_timeout(connection: &Connection) -> i64 {
    connection
        .query_row("PRAGMA busy_timeout", [], |row| row.get(0))
        .expect("the busy timeout")
}

/// The open's checkpoint, a commit's, the engine's checkpoint, the
/// purge's and the backup scrub's two.
#[test]
fn no_truncate_checkpoint_waits_on_a_lock() {
    let folder = tempfile::tempdir().expect("folder");
    let path = folder.path().join("bitwire.db");
    let store = SqliteStore::open(&path).expect("open");
    let mut connection = store.connection.lock().expect("connection");
    let backup = migrate::backup_path(&path, crate::latest_schema() - 1);
    let named = backup.to_str().expect("a UTF-8 path");
    connection.execute("VACUUM INTO ?1", [named]).expect("the copy");

    queries::commit(&mut connection, sealed_job()).expect("the job");
    let erased = queries::commit(&mut connection, vec![StateWrite::DeleteJob(JOB)]);
    assert_eq!(erased.ok(), Some(Checkpoint::Done));
    wal::truncate_wal(&connection).expect("the checkpoint");
    wal::purge(&mut connection).expect("the purge");
    backup_scrub::scrub(&mut connection, &path).expect("the backup scrub");

    assert_eq!(wal::seen::waits(), vec![0; 6]);
    assert_eq!(busy_timeout(&connection), ORDINARY_WAIT);
}

/// A checkpoint that fails, here because the connection itself is
/// reading, still gives the connection its busy timeout back.
#[test]
fn a_failed_checkpoint_keeps_the_busy_timeout_of_ordinary_statements() {
    let folder = tempfile::tempdir().expect("folder");
    let store = SqliteStore::open(&folder.path().join("bitwire.db")).expect("open");
    let connection = store.connection.lock().expect("connection");
    connection
        .execute_batch("BEGIN; SELECT count(*) FROM jobs;")
        .expect("read");

    let checkpointed = wal::truncate_wal(&connection);

    connection.execute_batch("COMMIT;").expect("end the read");
    assert!(checkpointed.is_err(), "a checkpoint inside a read passed");
    assert_eq!(busy_timeout(&connection), ORDINARY_WAIT);
}
