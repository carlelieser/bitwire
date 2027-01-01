use bw_core::bounded::Message;
use bw_core::ids::{JobId, QueueId};
use bw_core::job::{JobErrorKind, State};
use bw_core::ports::{
    FailureDetail, JobErrors, JobRecord, JobScheduling, JobStatus, RecordedFailure, StatePort, StateWrite,
};
use bw_core::time::Timestamp;
use bw_store_sqlite::SqliteStore;
use refinery::Target;
use rusqlite::Connection;
use rusqlite::functions::FunctionFlags;

use crate::support::{filled, job};

mod embedded {
    refinery::embed_migrations!("migrations");
}

const BEFORE_RETRY_KINDS: i32 = 28;
const RETRY_AT: Timestamp = Timestamp(90);

fn waiting(id: JobId, queue: QueueId, kind: JobErrorKind) -> JobRecord {
    JobRecord {
        status: JobStatus {
            state: State::Waiting,
            ..job(id, queue).status
        },
        scheduling: JobScheduling {
            retry_at: Some(RETRY_AT),
            ..job(id, queue).scheduling
        },
        errors: JobErrors {
            failure: Some(RecordedFailure {
                detail: Some(FailureDetail::ProxyNotSet),
                retry_kind: Some(kind),
                ..RecordedFailure::said(Message::cut("the manual proxy has no host or port"))
            }),
            ..job(id, queue).errors
        },
        ..job(id, queue)
    }
}

#[tokio::test]
async fn a_waiting_jobs_cause_is_read_back_after_the_store_reopens() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("bitwire.db");
    let (queue, id) = (QueueId::from_parts(1, 1), JobId::from_parts(1, 1));
    let store = SqliteStore::open(&path).expect("open");
    filled(&store, &[queue], &[waiting(id, queue, JobErrorKind::Network)]).await;
    let replaced = waiting(id, queue, JobErrorKind::HttpStatus);
    store
        .commit(vec![StateWrite::put_job(replaced.clone())])
        .await
        .expect("replace");
    drop(store);

    let reopened = SqliteStore::open(&path).expect("reopen");

    let read = reopened.job(id).await.expect("read").expect("kept");
    let cause = |job: &JobRecord| (job.status.state, job.scheduling.retry_at, job.errors.failure.clone());
    assert_eq!(cause(&read), cause(&replaced));
}

fn before_retry_kinds(path: &std::path::Path, job: JobId) {
    let mut connection = Connection::open(path).expect("raw open");
    // What the schema's triggers return does not matter here.
    connection
        .create_scalar_function("bw_search_words", 2, FunctionFlags::SQLITE_UTF8, |_| {
            Ok(String::new())
        })
        .expect("search words");
    connection
        .create_scalar_function("bw_sort_name", 1, FunctionFlags::SQLITE_UTF8, |_| {
            Ok(String::new())
        })
        .expect("sort name");
    embedded::migrations::runner()
        .set_target(Target::Version(BEFORE_RETRY_KINDS))
        .run(&mut connection)
        .expect("the schema before retry kinds");
    let queue = QueueId::from_parts(1, 1).to_string();
    connection
        .execute(
            "INSERT INTO queues (id, name, max_active) VALUES (?1, 'Main', 3)",
            [&queue],
        )
        .expect("queue");
    connection
        .execute(
            "INSERT INTO jobs (id, queue_id, name, input, state, created_at, retry_at, category)
             VALUES (?1, ?2, 'a.iso', 'https://example.com/a.iso', 'waiting', 1, 90, 'other')",
            [job.to_string(), queue],
        )
        .expect("job");
}

#[tokio::test]
async fn a_job_waiting_before_the_kind_was_kept_reads_with_none_and_takes_one_after() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("bitwire.db");
    let id = JobId::from_parts(1, 1);
    before_retry_kinds(&path, id);

    let store = SqliteStore::open(&path).expect("migrate");

    let read = store.job(id).await.expect("read").expect("kept");
    assert_eq!(
        (read.status.state, read.scheduling.retry_at, read.retry_kind()),
        (State::Waiting, Some(RETRY_AT), None)
    );
    let caused = waiting(id, read.queue, JobErrorKind::Network);
    store
        .commit(vec![StateWrite::put_job(caused)])
        .await
        .expect("cause");
    let read = store.job(id).await.expect("read").expect("kept");
    assert_eq!(read.retry_kind(), Some(JobErrorKind::Network));
}
