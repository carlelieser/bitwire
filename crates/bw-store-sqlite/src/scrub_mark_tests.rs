//! The store's connection here never waits on a lock, so a checkpoint
//! another connection holds back answers at once.

use std::cell::Cell;
use std::path::Path;

use bw_core::ids::{JobId, QueueId};
use bw_core::locator::Locator;
use bw_core::ports::{
    Checkpoint, JobPlacement, JobRecord, JobSource, JobStatus, QueueRecord, SealedContext, StatePort,
    StateWrite, StorageErrorKind,
};
use bw_core::time::Timestamp;
use rusqlite::{Connection, ffi};
use tempfile::TempDir;

use crate::{SqliteStore, queries};

pub(crate) const JOB: JobId = JobId::from_parts(1, 1);
const MARK: &str = "credentials.scrub_owed";

fn sealed(ciphertext: &[u8]) -> SealedContext {
    SealedContext {
        nonce: vec![7; 24],
        ciphertext: ciphertext.to_vec(),
    }
}

pub(crate) fn sealed_job() -> Vec<StateWrite> {
    let queue = QueueRecord {
        id: QueueId::from_parts(1, 1),
        name: "Main".into(),
        max_active: 3,
        directory: None,
        is_paused: false,
        download_limit: None,
        position: 0,
    };
    let link = Locator::parse("https://ann:secret@example.com/disk.iso").expect("URL");
    let job = JobRecord {
        source: JobSource {
            name: "disk.iso".to_owned(),
            ..JobRecord::queued(JOB, queue.id, link.clone()).source
        },
        status: JobStatus {
            created_at: Timestamp(1),
            ..JobRecord::queued(JOB, queue.id, link.clone()).status
        },
        placement: JobPlacement {
            category: bw_core::category::OTHER.to_owned(),
            ..JobRecord::queued(JOB, queue.id, link.clone()).placement
        },
        ..JobRecord::queued(JOB, queue.id, link)
    };
    vec![
        StateWrite::PutQueue(queue),
        StateWrite::put_job(job),
        StateWrite::PutRequestContext {
            job: JOB,
            sealed: sealed(b"sealed-context-bytes"),
        },
    ]
}

struct Held {
    folder: TempDir,
    store: SqliteStore,
    reader: Connection,
}

impl Held {
    async fn new() -> Self {
        let folder = tempfile::tempdir().expect("folder");
        let path = folder.path().join("bitwire.db");
        let store = SqliteStore::open(&path).expect("open");
        store
            .connection
            .lock()
            .expect("connection")
            .execute_batch("PRAGMA busy_timeout = 0")
            .expect("no wait");
        store.commit(sealed_job()).await.expect("the job");
        let reader = Connection::open(&path).expect("reader");
        Self {
            folder,
            store,
            reader,
        }
    }

    fn read(&self) {
        self.reader
            .execute_batch("BEGIN; SELECT count(*) FROM jobs;")
            .expect("read");
    }

    fn end_read(&self) {
        self.reader.execute_batch("COMMIT;").expect("end the read");
    }

    async fn mark(&self) -> Option<String> {
        self.store.setting(MARK).await.expect("the mark")
    }

    fn commit_then(
        &self,
        writes: Vec<StateWrite>,
        checkpoint: impl FnOnce(&Connection) -> rusqlite::Result<()>,
    ) -> rusqlite::Result<Checkpoint> {
        let mut connection = self.store.connection.lock().expect("connection");
        queries::commit_then(&mut connection, writes, checkpoint)
    }

    async fn move_writes(&self) -> Vec<StateWrite> {
        let mut job = self.store.job(JOB).await.expect("read").expect("the job");
        job.source.input = job.source.input.without_login();
        job.source.context_revision += 1;
        let mark = StateWrite::PutSetting {
            key: MARK.to_owned(),
            value: "1".to_owned(),
        };
        let context = StateWrite::PutRequestContext {
            job: JOB,
            sealed: sealed(b"moved-context-bytes"),
        };
        vec![
            context,
            StateWrite::DeleteLastResponse(JOB),
            mark,
            StateWrite::put_job(job),
        ]
    }
}

fn copy_files(from: &Path, to: &Path) {
    for name in ["bitwire.db", "bitwire.db-wal"] {
        std::fs::copy(from.join(name), to.join(name)).expect("copy");
    }
}

fn failing_with(code: i32) -> impl FnOnce(&Connection) -> rusqlite::Result<()> {
    move |_: &Connection| {
        let fault = ffi::Error::new(code);
        Err(rusqlite::Error::SqliteFailure(fault, None))
    }
}

#[tokio::test]
async fn a_context_deleted_while_another_connection_reads_the_log_is_stored_with_the_scrub_owed() {
    let held = Held::new().await;
    held.read();

    let deleted = held.store.commit(vec![StateWrite::DeleteJob(JOB)]).await;

    let checkpoint = deleted.map(|committed| committed.checkpoint);
    assert_eq!(checkpoint, Ok(Checkpoint::Busy));
    assert_eq!(held.store.job(JOB).await.expect("read"), None);
    assert_eq!(held.mark().await.as_deref(), Some("1"));
    held.end_read();
}

#[tokio::test]
async fn a_deleting_commit_whose_checkpoint_fails_with_an_io_error_is_stored_with_the_scrub_owed() {
    let held = Held::new().await;

    let deleted = held.commit_then(vec![StateWrite::DeleteJob(JOB)], failing_with(ffi::SQLITE_IOERR));

    let is_failed = matches!(deleted, Ok(Checkpoint::Failed(StorageErrorKind::Io)));
    assert!(is_failed, "{deleted:?}");
    assert_eq!(held.store.job(JOB).await.expect("read"), None);
    assert_eq!(held.mark().await.as_deref(), Some("1"));
}

#[tokio::test]
async fn a_checkpoint_that_finds_the_disk_full_reports_no_space() {
    let held = Held::new().await;

    let deleted = held.commit_then(vec![StateWrite::DeleteJob(JOB)], failing_with(ffi::SQLITE_FULL));

    let is_full = matches!(deleted, Ok(Checkpoint::Failed(StorageErrorKind::NoSpace)));
    assert!(is_full, "{deleted:?}");
}

#[tokio::test]
async fn a_checkpoint_that_fails_on_disk_is_named_by_its_kind() {
    let named = [
        (ffi::SQLITE_IOERR_FSYNC, StorageErrorKind::Io),
        (ffi::SQLITE_READONLY, StorageErrorKind::PermissionDenied),
        (ffi::SQLITE_CORRUPT, StorageErrorKind::Other),
    ];
    for (code, kind) in named {
        let held = Held::new().await;

        let deleted = held.commit_then(vec![StateWrite::DeleteJob(JOB)], failing_with(code));

        assert_eq!(deleted.ok(), Some(Checkpoint::Failed(kind)), "SQLite code {code}");
    }
}

#[tokio::test]
async fn a_link_login_move_whose_checkpoint_is_busy_is_stored() {
    let held = Held::new().await;
    let moved = held.move_writes().await;
    held.read();

    let committed = held.store.commit(moved).await;

    let checkpoint = committed.map(|committed| committed.checkpoint);
    assert_eq!(checkpoint, Ok(Checkpoint::Busy));
    let job = held.store.job(JOB).await.expect("read").expect("the job");
    assert!(!job.source.input.has_login(), "the move was not stored");
    assert_eq!(job.source.context_revision, 1);
    assert_eq!(held.mark().await.as_deref(), Some("1"));
    held.end_read();
}

/// The connection is gone after the commit, before its checkpoint.
#[tokio::test]
async fn a_crash_between_a_deleting_commit_and_its_checkpoint_leaves_the_mark_for_the_next_open() {
    let held = Held::new().await;
    let crashed = tempfile::tempdir().expect("folder");
    let crash = |_: &Connection| {
        copy_files(held.folder.path(), crashed.path());
        Ok(())
    };
    held.commit_then(vec![StateWrite::DeleteJob(JOB)], crash)
        .expect("delete");

    let reopened = SqliteStore::open(&crashed.path().join("bitwire.db")).expect("open");

    let mark = reopened.setting(MARK).await.expect("the mark");
    assert_eq!(mark.as_deref(), Some("1"));
}

/// An empty log is not a clean store, as a backup may still hold the
/// context.
#[tokio::test]
async fn a_checkpoint_that_empties_the_log_leaves_the_mark_for_the_engines_scrub() {
    let held = Held::new().await;

    let deleted = held.store.commit(vec![StateWrite::DeleteJob(JOB)]).await;

    let checkpoint = deleted.map(|committed| committed.checkpoint);
    assert_eq!(checkpoint, Ok(Checkpoint::Done));
    assert_eq!(held.mark().await.as_deref(), Some("1"));
}

#[tokio::test]
async fn a_mark_a_busy_deletion_left_stays_after_a_later_checkpoint_empties_the_log() {
    let held = Held::new().await;
    held.read();
    let replace = StateWrite::PutRequestContext {
        job: JOB,
        sealed: sealed(b"replacing-context-bytes"),
    };
    let replaced = held.store.commit(vec![replace]).await.expect("replace");
    assert_eq!(replaced.checkpoint, Checkpoint::Busy);
    held.end_read();

    let deleted = held.store.commit(vec![StateWrite::DeleteJob(JOB)]).await;

    let checkpoint = deleted.map(|committed| committed.checkpoint);
    assert_eq!(checkpoint, Ok(Checkpoint::Done));
    assert_eq!(held.mark().await.as_deref(), Some("1"));
}

#[tokio::test]
async fn a_commit_that_erases_no_context_neither_checkpoints_nor_marks() {
    let held = Held::new().await;
    let mut job = held.store.job(JOB).await.expect("read").expect("the job");
    job.source.name = "renamed.iso".to_owned();
    let has_checkpointed = Cell::new(false);
    let checkpoint = |_: &Connection| {
        has_checkpointed.set(true);
        Ok(())
    };

    let renamed = held.commit_then(vec![StateWrite::put_job(job)], checkpoint);

    assert_eq!(renamed.ok(), Some(Checkpoint::NotNeeded));
    assert!(
        !has_checkpointed.get(),
        "a commit that erases nothing checkpointed"
    );
    assert_eq!(held.mark().await, None);
}
