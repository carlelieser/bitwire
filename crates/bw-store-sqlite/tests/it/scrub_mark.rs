//! A deleted or replaced request context that a copy taken before a
//! migration still holds: emptying the store's log leaves that copy as it
//! was, so the scrub stays owed until the backups are scrubbed too (#607).
//! The scrub deletes there a context the live store no longer holds, and
//! puts a replaced one's live row, revision and all, in its place (#622).

use std::path::{Path, PathBuf};

use bw_core::ids::{JobId, QueueId};
use bw_core::ports::{Checkpoint, SealedContext, StatePort, StateWrite};
use bw_store_sqlite::SqliteStore;
use rusqlite::{Connection, OptionalExtension};
use tempfile::TempDir;

use crate::support;

const JOB: JobId = JobId::from_parts(1, 1);
const QUEUE: QueueId = QueueId::from_parts(1, 1);
const SEALED: &[u8] = b"sealed-context-bytes";
const REPLACED: &[u8] = b"replacing-context-bytes";
const MARK: &str = "credentials.scrub_owed";

/// A job's sealed context and its revision, as one database stores them.
type Row = (Vec<u8>, Vec<u8>, u32);

/// A store holding a job, and the path a migration's copy of it takes.
struct Backed {
    folder: TempDir,
    store: SqliteStore,
    backup: PathBuf,
}

impl Backed {
    /// A store whose job has [`SEALED`] as its context, copied as a
    /// migration copies it, with `VACUUM INTO`.
    async fn new() -> Self {
        let backed = Self::open().await;
        backed.seal(SEALED, 0).await;
        backed.copy();
        backed
    }

    async fn open() -> Self {
        let folder = tempfile::tempdir().expect("folder");
        let path = folder.path().join("bitwire.db");
        let store = SqliteStore::open(&path).expect("open");
        support::filled(&store, &[QUEUE], &[support::job(JOB, QUEUE)]).await;
        let backup = SqliteStore::backup_path(&path, bw_store_sqlite::latest_schema() - 1);
        Self {
            folder,
            store,
            backup,
        }
    }

    /// Stores `ciphertext` as the job's context, sealed under `revision`.
    async fn seal(&self, ciphertext: &[u8], revision: u32) {
        let mut job = support::job(JOB, QUEUE);
        job.context_revision = revision;
        let sealed = SealedContext {
            nonce: vec![u8::try_from(revision).expect("small"); 24],
            ciphertext: ciphertext.to_vec(),
        };
        let context = StateWrite::PutRequestContext { job: JOB, sealed };
        let writes = vec![StateWrite::put_job(job), context];
        self.store.commit(writes).await.expect("the context");
    }

    fn copy(&self) {
        let named = self.backup.to_str().expect("a UTF-8 path");
        let copier = Connection::open(self.folder.path().join("bitwire.db")).expect("copier");
        copier.execute("VACUUM INTO ?1", [named]).expect("the copy");
    }

    fn wal(&self) -> PathBuf {
        self.folder.path().join("bitwire.db-wal")
    }

    async fn mark(&self) -> Option<String> {
        self.store.setting(MARK).await.expect("the mark")
    }

    async fn live_row(&self) -> Row {
        let sealed = self.store.request_context(JOB).await.expect("read");
        let sealed = sealed.expect("the live context");
        let job = self.store.job(JOB).await.expect("read").expect("the job");
        (sealed.nonce, sealed.ciphertext, job.context_revision)
    }

    fn backup_row(&self) -> Option<Row> {
        let copy = Connection::open(&self.backup).expect("the copy");
        let sql = "SELECT nonce, ciphertext, context_revision
                   FROM request_ctx JOIN jobs ON jobs.id = request_ctx.job_id WHERE job_id = ?1";
        let row = |row: &rusqlite::Row<'_>| Ok((row.get(0)?, row.get(1)?, row.get(2)?));
        copy.query_row(sql, [JOB.to_string()], row)
            .optional()
            .expect("read")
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

/// #554 item 2: a cleared sign-in's job stays, and the copy loses the
/// context the live store no longer holds for it.
#[tokio::test]
async fn a_backup_scrub_deletes_a_cleared_sign_ins_context_from_the_backup() {
    let backed = Backed::new().await;
    backed
        .store
        .commit(vec![StateWrite::DeleteRequestContext(JOB)])
        .await
        .expect("clear");

    backed.store.scrub_backups().await.expect("scrub");

    assert_eq!(backed.backup_row(), None, "the copy still holds the context");
    assert!(!holds(&backed.backup, SEALED), "the copy's file still holds it");
}

/// R1: the copy's row becomes the live one, key id, revision and all.
#[tokio::test]
async fn a_backup_scrub_puts_a_replaced_contexts_live_row_and_revision_in_the_backup() {
    let backed = Backed::new().await;
    backed.seal(REPLACED, 1).await;
    assert_eq!(backed.mark().await.as_deref(), Some("1"));

    backed.store.scrub_backups().await.expect("scrub");

    assert_eq!(backed.backup_row(), Some(backed.live_row().await));
    assert!(
        !holds(&backed.backup, SEALED),
        "the copy still holds the older context"
    );
    assert_eq!(backed.mark().await.as_deref(), Some("1"));
}

/// R2: a copy taken before the job had a context gains none.
#[tokio::test]
async fn a_backup_scrub_adds_no_context_to_a_backup_that_had_none() {
    let backed = Backed::open().await;
    backed.copy();
    backed.seal(SEALED, 0).await;
    backed.seal(REPLACED, 1).await;
    assert_eq!(backed.mark().await.as_deref(), Some("1"));

    backed.store.scrub_backups().await.expect("scrub");

    assert_eq!(backed.backup_row(), None);
}
