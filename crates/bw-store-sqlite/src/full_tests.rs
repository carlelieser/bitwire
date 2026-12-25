use bw_core::ports::{StateErrorKind, StatePort, StateWrite};
use rusqlite::ffi;

use crate::{SqliteStore, codec};

/// A page limit at the store's current size stands in for a full disk.
#[tokio::test]
async fn a_write_the_disk_has_no_room_for_is_no_space() {
    let store = SqliteStore::in_memory().expect("open");
    store
        .connection
        .lock()
        .expect("connection")
        .execute_batch("PRAGMA max_page_count = 1;")
        .expect("no room to grow");
    let large = StateWrite::PutSetting {
        key: "large".to_owned(),
        value: "x".repeat(1 << 20),
    };

    let written = store.commit(vec![large]).await;

    let kind = written.map(|_| ()).map_err(|error| error.kind);
    assert_eq!(kind, Err(StateErrorKind::NoSpace));
}

#[test]
fn an_io_error_stays_io() {
    let failure = rusqlite::Error::SqliteFailure(ffi::Error::new(ffi::SQLITE_IOERR_WRITE), None);

    assert_eq!(codec::state_error(failure).kind, StateErrorKind::Io);
}
