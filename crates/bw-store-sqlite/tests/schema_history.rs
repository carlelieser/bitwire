use bw_core::ports::StateErrorKind;
use bw_store_sqlite::{SqliteStore, latest_schema};
use rusqlite::Connection;

/// A database at the latest schema whose history then runs `sql`.
fn edited_history(path: &std::path::Path, sql: &str, version: u32) {
    drop(SqliteStore::open(path).expect("open"));
    let connection = Connection::open(path).expect("raw open");
    connection.execute(sql, [version]).expect("edit history");
}

#[test]
fn a_history_that_skips_a_version_is_refused_not_skipped() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("bitwire.db");
    let landed_later = latest_schema() - 1;
    edited_history(
        &path,
        "DELETE FROM refinery_schema_history WHERE version = ?1",
        landed_later,
    );

    let error = SqliteStore::open(&path).expect_err("a gap must be refused");

    assert_eq!(error.kind, StateErrorKind::SchemaGap);
}

#[test]
fn an_unknown_version_past_a_gap_is_refused_as_newer() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("bitwire.db");
    edited_history(
        &path,
        "INSERT INTO refinery_schema_history (version, name, applied_on, checksum) VALUES (?1, 'future', '', '0')",
        latest_schema() + 2,
    );

    let error = SqliteStore::open(&path).expect_err("an unknown version must be refused");

    assert_eq!(error.kind, StateErrorKind::NewerSchema);
}
