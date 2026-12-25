//! Another program reading the database holds every checkpoint back. The
//! engine does not wait for it: each checkpoint answers busy at once, the
//! start goes on with the scrub owed, and the next checkpoint interval
//! after the reader goes settles it (#651). A move whose checkpoint is
//! held back is still stored (K7), and a start with no scrub owed whose
//! checkpoints are held back owes and warns of nothing (K6, #570).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use bw_app::LoginWarning;
use bw_core::ports::StatePort;
use bw_testkit::fakes::MemoryCredentials;
use rusqlite::Connection;
use tempfile::TempDir;

use super::backed::RETRIES;
use super::fixture::{INTERVAL, JOB, PATH, Setup, assert_not_stored, protected, stored_before};

struct Folders {
    data: TempDir,
    folder: TempDir,
    credentials: Arc<MemoryCredentials>,
}

impl Folders {
    fn new() -> Self {
        Self {
            data: tempfile::tempdir().expect("data"),
            folder: tempfile::tempdir().expect("folder"),
            credentials: Arc::new(MemoryCredentials::default()),
        }
    }

    fn database(&self) -> PathBuf {
        self.data.path().join("bitwire.db")
    }

    fn setup(&self) -> Setup {
        Setup::new(self.data.path(), self.folder.path(), &self.credentials)
    }
}

/// Another connection to the database at `path`, with a read open on the
/// frames its log holds now.
fn reading(path: &Path) -> Connection {
    let reader = Connection::open(path).expect("reader");
    reader
        .execute_batch("BEGIN; SELECT count(*) FROM jobs;")
        .expect("read");
    reader
}

fn end_read(reader: Connection) {
    reader.execute_batch("COMMIT;").expect("end the read");
}

#[tokio::test]
async fn a_start_while_another_program_reads_the_database_goes_on_at_once_with_the_scrub_owed() {
    let (_server, link) = protected().await;
    let folders = Folders::new();
    stored_before(&folders.database(), &link, "paused:user");
    let setup = folders.setup();
    let reader = reading(&folders.database());

    let (opened, waits) = setup.open_driven().await;

    assert_eq!(waits, RETRIES);
    assert_eq!(opened.mark().await.as_deref(), Some("1"));
    let mut owed = opened.engine.scrub_owed();
    assert!(*owed.borrow(), "the scrub is not owed");
    end_read(reader);
    let retry = opened
        .clock
        .sleeping(|sleeper| sleeper.due - sleeper.started == INTERVAL);
    opened.clock.advance_to(retry.await.due);
    let settled = owed.wait_for(|is_owed| !is_owed).await;
    settled.expect("the engine lives");
    assert_eq!(opened.mark().await, None);
    assert_not_stored(folders.data.path());
    opened.engine.stop().await;
}

/// K7: the move is stored and counted as moved, though its checkpoint
/// never empties the log.
#[tokio::test]
async fn a_link_login_move_whose_checkpoint_another_program_holds_back_is_stored() {
    let (_server, link) = protected().await;
    let folders = Folders::new();
    stored_before(&folders.database(), &link, "paused:user");
    let setup = folders.setup();
    let reader = reading(&folders.database());

    let (opened, _) = setup.open_driven().await;

    let job = opened.store.job(JOB).await.expect("read").expect("the job");
    assert!(!job.input.has_login(), "the move was not stored");
    assert_eq!(job.context_revision, 1);
    let owed = LoginWarning::CredentialsScrubOwed;
    assert_eq!(opened.engine.login_warnings(), vec![owed]);
    let lines = opened.lines();
    let is_not_moved = lines.iter().any(|line| line.starts_with("link_logins_not_moved"));
    assert!(!is_not_moved, "{lines:?}");
    assert_eq!(opened.mark().await.as_deref(), Some("1"));
    end_read(reader);
    opened.engine.stop().await;
}

/// K6: the store's own checkpoint at open is held back, so the log keeps
/// its frames, yet with no mark it holds no erased secret: nothing is
/// owed and nothing is warned of.
#[tokio::test]
async fn a_start_whose_checkpoints_another_program_holds_back_with_no_scrub_owed_warns_of_nothing() {
    let (server, _) = protected().await;
    let folders = Folders::new();
    stored_before(&folders.database(), &server.url(PATH), "paused:user");
    let journal = Connection::open(folders.database()).expect("open");
    journal
        .execute_batch("PRAGMA journal_mode = WAL;")
        .expect("a write-ahead log");
    let reader = reading(&folders.database());
    let setup = folders.setup();

    let (opened, waits) = setup.open_driven().await;

    let log = folders.data.path().join("bitwire.db-wal");
    let frames = std::fs::metadata(log).expect("the log").len();
    assert!(frames > 0, "the open's checkpoint emptied the log");
    assert_eq!(waits, Vec::<Duration>::new(), "a checkpoint was retried");
    assert_eq!(opened.mark().await, None);
    assert!(!*opened.engine.scrub_owed().borrow(), "the scrub is owed");
    assert_eq!(opened.engine.login_warnings(), Vec::new());
    let lines = opened.lines();
    let is_warned = lines
        .iter()
        .any(|line| line.starts_with("credentials_scrub_owed"));
    assert!(!is_warned, "{lines:?}");
    end_read(reader);
    drop(journal);
    opened.engine.stop().await;
}
