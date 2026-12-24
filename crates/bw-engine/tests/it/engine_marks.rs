//! Every key the engine writes into its settings by itself, on the paths
//! [`used_engine`] drives, is listed in the store's `ENGINE_MARKS`, and no
//! setting the person sets is, so the welcome migration never takes a mark
//! for the person's setting or a setting for a mark (ARCHITECTURE §8.1).
//! The clock never moves, so the first reading is still watched when the
//! engine stops: `history.pending` is written, while `history.seen`,
//! `history.highest` and `history.ageing`, which a believed reading or a
//! hold writes, are not reached.

use bw_app::{AddJob, NewJob};
use bw_core::api::settings::SETTING_KINDS;
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_store_sqlite::ENGINE_MARKS;
use bw_testkit::server::{FaultServer, Resource};

use crate::support::stored::{FRESH, Stored, secrets};

/// The keys of every row in the data folder's `settings` table.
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

/// A first start, a download with a request context that completes, a
/// browser's extension connecting, and a stop, which waits for the
/// history's pass under way and then stores the time itself, so the clock
/// marks are written whatever the pass's scheduling.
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
    let id = stored.engine.add(new).await.expect("add").id;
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
    ] {
        assert!(keys.iter().any(|key| key == mark), "{mark} was written: {keys:?}");
    }
}

#[test]
fn no_engine_mark_is_a_setting() {
    let settings: Vec<&&str> = ENGINE_MARKS.iter().filter(|mark| is_setting(mark)).collect();

    assert!(settings.is_empty(), "settings listed as marks: {settings:?}");
}
