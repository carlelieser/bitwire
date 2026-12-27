//! Every key the engine writes into its settings by itself must be in the
//! store's `ENGINE_MARKS`, and no setting the person sets may be, so the
//! welcome migration never mistakes one for the other. The clock never
//! moves, so `history.seen`, `history.highest` and `history.ageing` are not
//! reached.

use bw_app::{AddJob, Batch, NewJob};
use bw_core::api::add::{AddStart, OnDuplicate};
use bw_core::api::settings::SETTING_KINDS;
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_store_sqlite::ENGINE_MARKS;
use bw_testkit::server::{FaultServer, Resource};

use crate::support::stored::{FRESH, Stored, secrets};

fn stored_keys(stored: &Stored) -> Vec<String> {
    let path = stored.data.path().join("bitwire.db");
    let connection = rusqlite::Connection::open(path).expect("raw open");
    let mut statement = connection.prepare("SELECT key FROM settings").expect("query");
    let keys = statement.query_map([], |row| row.get(0)).expect("rows");
    keys.collect::<Result<_, _>>().expect("keys")
}

fn is_setting(key: &str) -> bool {
    SETTING_KINDS.iter().any(|(name, _)| *name == key)
}

/// The stop waits for the history's pass under way and then stores the
/// time itself, so the clock marks are written whatever the scheduling.
async fn used_engine() -> Stored {
    let server = FaultServer::start().await;
    server.serve(FRESH, Resource::new(&b"fresh"[..]));
    let stored = Stored::start().await;
    let job = AddJob {
        input: Locator::Url(server.url(FRESH)),
        directory: None,
        queue: None,
    };
    let new = NewJob {
        context: secrets(),
        ..job.into()
    };
    let batch = Batch {
        on_duplicate: OnDuplicate::Add,
        start: AddStart::Queued,
        is_capture: true,
    };
    let added = stored.engine.add_batch(vec![new], batch).await.expect("add");
    let id = added.jobs.into_iter().next().expect("a job").id;
    assert_eq!(stored.ended(id).await, State::Complete);
    let extension = "abcdefghijklmnopabcdefghijklmnop";
    stored
        .engine
        .note_browser_connected("chrome", extension)
        .await
        .expect("connect");
    stored.engine.stop().await;
    stored
}

#[tokio::test]
async fn every_key_the_engine_writes_by_itself_is_an_engine_mark() {
    let stored = used_engine().await;

    let keys = stored_keys(&stored);

    let unlisted: Vec<&String> = keys
        .iter()
        .filter(|key| !is_setting(key) && !ENGINE_MARKS.contains(&key.as_str()))
        .collect();
    assert!(unlisted.is_empty(), "written but not marks: {unlisted:?}");
    for mark in [
        "queues.default",
        "contexts.key_id",
        "history.started",
        "history.completions",
        "history.read",
        "history.pending",
        "capture.connected",
        "capture.recent",
    ] {
        assert!(keys.iter().any(|key| key == mark), "{mark} was written: {keys:?}");
    }
}

#[test]
fn no_engine_mark_is_a_setting() {
    let settings: Vec<&&str> = ENGINE_MARKS.iter().filter(|mark| is_setting(mark)).collect();

    assert!(settings.is_empty(), "settings listed as marks: {settings:?}");
}
