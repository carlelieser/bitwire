//! A deleted request context that a copy taken before a migration still
//! holds: emptying the store's log leaves that copy as it was, so the
//! scrub stays owed until the backups are scrubbed too (#607).

use std::path::{Path, PathBuf};

use bw_core::ids::{JobId, QueueId};
use bw_core::ports::{Checkpoint, SealedContext, StatePort, StateWrite};
use bw_store_sqlite::SqliteStore;
use rusqlite::Connection;
use tempfile::TempDir;

use crate::support;

const JOB: JobId = JobId::from_parts(1, 1);
const QUEUE: QueueId = QueueId::from_parts(1, 1);
const SEALED: &[u8] = b"sealed-context-bytes";
const MARK: &str = "credentials.scrub_owed";

/// A store holding a job with [`SEALED`] as its context, and a copy of
/// it as a migration takes one, with `VACUUM INTO`.
struct Backed {
    folder: TempDir,
    store: SqliteStore,
    backup: PathBuf,
}

impl Backed {
    async fn new() -> Self {
        let folder = tempfile::tempdir().expect("folder");
        let path = folder.path().join("bitwire.db");
        let store = SqliteStore::open(&path).expect("open");
        support::filled(&store, &[QUEUE], &[support::job(JOB, QUEUE)]).await;
        let sealed = SealedContext {
            nonce: vec![7; 24],
            ciphertext: SEALED.to_vec(),
        };
        let context = StateWrite::PutRequestContext { job: JOB, sealed };
        store.commit(vec![context]).await.expect("the context");
        let backup = SqliteStore::backup_path(&path, bw_store_sqlite::latest_schema() - 1);
        let named = backup.to_str().expect("a UTF-8 path");
        let copier = Connection::open(&path).expect("copier");
        copier.execute("VACUUM INTO ?1", [named]).expect("the copy");
        Self {
            folder,
            store,
            backup,
        }
    }

    fn wal(&self) -> PathBuf {
        self.folder.path().join("bitwire.db-wal")
    }

    async fn mark(&self) -> Option<String> {
        self.store.setting(MARK).await.expect("the mark")
    }
}

fn holds(path: &Path, needle: &[u8]) -> bool {
    let bytes = std::fs::read(path).expect("read");
    bytes.windows(needle.len()).any(|window| window == needle)
}

/// M1.
#[tokio::test]
async fn a_deletion_whose_checkpoint_empties_the_log_stays_owed_while_a_backup_holds_the_context() {
    let backed = Backed::new().await;
    assert!(holds(&backed.backup, SEALED), "the copy holds the context");

    let deleted = backed.store.commit(vec![StateWrite::DeleteJob(JOB)]).await;

    let checkpoint = deleted.map(|committed| committed.checkpoint);
    assert_eq!(checkpoint, Ok(Checkpoint::Done));
    let log = std::fs::metadata(backed.wal()).expect("the log").len();
    assert_eq!(log, 0, "the log was not emptied");
    assert!(holds(&backed.backup, SEALED), "the copy changed");
    assert_eq!(backed.mark().await.as_deref(), Some("1"));
}

/// M3, the store's part: the scrub of the backups deletes there the
/// context the live store no longer has; clearing the mark is the
/// engine's own commit.
#[tokio::test]
async fn a_backup_scrub_deletes_the_context_of_a_deleted_job_from_the_backup() {
    let backed = Backed::new().await;
    backed
        .store
        .commit(vec![StateWrite::DeleteJob(JOB)])
        .await
        .expect("delete");

    backed.store.scrub_backups().await.expect("scrub");

    assert!(!holds(&backed.backup, SEALED), "the copy still holds the context");
    assert_eq!(backed.mark().await.as_deref(), Some("1"));
}
