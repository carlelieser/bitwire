//! The start's own pass (A-164): a credential store that does not answer,
//! or not within the deadline, leaves the login where it was with a
//! warning, and the next start moves it; a copy taken before the migration
//! and restored still signs in.

use std::sync::Arc;

use bw_app::LoginWarning;
use bw_core::job::State;
use bw_core::ports::StatePort;
use bw_store_sqlite::SqliteStore;
use bw_testkit::fakes::MemoryCredentials;

use super::fixture::{DEADLINE, JOB, Opened, Setup, assert_not_stored, protected, stored_before};

/// On one thread, so a pass the start did not wait for has not run when
/// the start returns.
#[tokio::test]
async fn a_login_the_credential_store_does_not_take_waits_for_the_next_start() {
    let (_server, link) = protected().await;
    let (data, folder) = (
        tempfile::tempdir().expect("data"),
        tempfile::tempdir().expect("folder"),
    );
    stored_before(&data.path().join("bitwire.db"), &link, "paused:user");
    let credentials = Arc::new(MemoryCredentials::default());
    credentials.set_unavailable(true);

    let opened = Opened::start(data.path(), folder.path(), &credentials).await;

    let not_moved = LoginWarning::LinkLoginsNotMoved { count: 1 };
    assert_eq!(opened.engine.login_warnings(), vec![not_moved]);
    let lines = opened.lines();
    let is_warned = lines.iter().any(|line| line.starts_with("link_logins_not_moved"));
    assert!(is_warned, "{lines:?}");
    assert!(opened.engine.job(JOB).await.expect("job").input.has_login());
    opened.engine.stop().await;
    drop(opened);
    credentials.set_unavailable(false);
    let again = Opened::start(data.path(), folder.path(), &credentials).await;
    assert!(!again.engine.job(JOB).await.expect("job").input.has_login());
    assert_eq!(again.engine.login_warnings(), Vec::new());
    again.engine.stop().await;
    assert_not_stored(data.path());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_credential_store_that_does_not_answer_in_time_leaves_the_login_for_its_attempt() {
    let (server, link) = protected().await;
    let (data, folder) = (
        tempfile::tempdir().expect("data"),
        tempfile::tempdir().expect("folder"),
    );
    let database = data.path().join("bitwire.db");
    stored_before(&database, &link, "paused:user");
    let credentials = Arc::new(MemoryCredentials::default());
    // A key the store names, so sealing fetches it, and the fetch waits.
    let key = "00112233445566778899aabbccddeeff";
    let named = "INSERT INTO settings (key, value) VALUES ('contexts.key_id', ?1)";
    let raw = rusqlite::Connection::open(&database).expect("raw open");
    raw.execute(named, [key]).expect("name the key");
    drop(raw);
    credentials.put(&format!("request-context-key-{key}"), &"ab".repeat(32));
    credentials.set_held(true);
    let setup = Setup::new(data.path(), folder.path(), &credentials);
    let clock = Arc::clone(&setup.clock);

    let mut opening = tokio::spawn(setup.open());
    let deadline = clock.sleeping(|sleeper| sleeper.due - sleeper.started == DEADLINE);
    tokio::select! {
        biased;
        _ = &mut opening => panic!("the start returned while the credential store was held"),
        sleeper = deadline => clock.advance_to(sleeper.due),
    }
    let opened = opening.await.expect("the start ends");

    let not_moved = LoginWarning::LinkLoginsNotMoved { count: 1 };
    assert_eq!(opened.engine.login_warnings(), vec![not_moved]);
    assert!(opened.engine.job(JOB).await.expect("job").input.has_login());
    assert!(server.requests().is_empty(), "nothing is sent from the link");
    credentials.set_held(false);
    opened.engine.resume(JOB).await.expect("resume");
    assert_eq!(opened.ended().await, State::Complete);
    assert!(!opened.engine.job(JOB).await.expect("job").input.has_login());
    let sent = server.requests().pop().expect("a request");
    assert!(
        sent.header("authorization").is_some(),
        "the attempt moved it and signs in"
    );
    opened.engine.stop().await;
    assert_not_stored(data.path());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_restored_copy_from_before_the_migration_still_signs_in() {
    let (server, link) = protected().await;
    let (data, folder) = (
        tempfile::tempdir().expect("data"),
        tempfile::tempdir().expect("folder"),
    );
    let database = data.path().join("bitwire.db");
    stored_before(&database, &link, "paused:user");
    let credentials = Arc::new(MemoryCredentials::default());
    let opened = Opened::start(data.path(), folder.path(), &credentials).await;
    opened.engine.stop().await;
    drop(opened);

    for suffix in ["-wal", "-shm"] {
        let journal = data.path().join(format!("bitwire.db{suffix}"));
        if journal.exists() {
            std::fs::remove_file(journal).expect("remove a journal");
        }
    }
    std::fs::copy(SqliteStore::backup_path(&database, 15), &database).expect("restore");

    let restored = SqliteStore::open(&database).expect("open the restored copy");
    let job = restored.job(JOB).await.expect("read").expect("the job");
    assert!(!job.input.has_login(), "the restored link holds no login");
    drop(restored);
    let opened = Opened::start(data.path(), folder.path(), &credentials).await;
    opened.engine.resume(JOB).await.expect("resume");
    assert_eq!(opened.ended().await, State::Complete);
    let sent = server.requests().pop().expect("a request");
    assert!(
        sent.header("authorization")
            .is_some_and(|value| value.starts_with("Basic ")),
        "the restored job signs in from its request context"
    );
    opened.engine.stop().await;
}
