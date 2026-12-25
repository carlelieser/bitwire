//! Another program reading the database holds every checkpoint back. The
//! engine does not wait for it: each checkpoint answers busy at once, the
//! start goes on with the scrub owed, and the next checkpoint interval
//! after the reader goes settles it (#651).

use std::sync::Arc;
use std::time::{Duration, Instant};

use bw_testkit::fakes::MemoryCredentials;
use rusqlite::Connection;

use super::backed::RETRIES;
use super::fixture::{INTERVAL, Setup, assert_not_stored, protected, stored_before};

/// How long the start may take with the reader there.
const LISTENS: Duration = Duration::from_secs(3);
/// How long a test waits on what must not hang, in real time.
const HANG: Duration = Duration::from_secs(60);

#[tokio::test]
async fn a_start_while_another_program_reads_the_database_goes_on_at_once_with_the_scrub_owed() {
    let (_server, link) = protected().await;
    let (data, folder) = (
        tempfile::tempdir().expect("data"),
        tempfile::tempdir().expect("folder"),
    );
    let path = data.path().join("bitwire.db");
    stored_before(&path, &link, "paused:user");
    let credentials = Arc::new(MemoryCredentials::default());
    let setup = Setup::new(data.path(), folder.path(), &credentials);
    let reader = Connection::open(&path).expect("reader");
    reader
        .execute_batch("BEGIN; SELECT count(*) FROM jobs;")
        .expect("read");

    let started = Instant::now();
    let opening = tokio::time::timeout(HANG, setup.open_driven()).await;
    let took = started.elapsed();

    let (opened, waits) = opening.expect("the start ends");
    assert!(took < LISTENS, "the start took {took:?}");
    assert_eq!(waits, RETRIES);
    assert_eq!(opened.mark().await.as_deref(), Some("1"));
    let mut owed = opened.engine.scrub_owed();
    assert!(*owed.borrow(), "the scrub is not owed");
    reader.execute_batch("COMMIT;").expect("end the read");
    drop(reader);
    let retry = opened
        .clock
        .sleeping(|sleeper| sleeper.due - sleeper.started == INTERVAL);
    opened.clock.advance_to(retry.await.due);
    let settled = tokio::time::timeout(HANG, owed.wait_for(|is_owed| !is_owed)).await;
    settled.expect("the scrub settles").expect("the engine lives");
    assert_eq!(opened.mark().await, None);
    assert_not_stored(data.path());
    opened.engine.stop().await;
}
