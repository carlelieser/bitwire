use bw_core::ids::{JobId, QueueId};
use bw_core::locator::Locator;
use bw_core::ports::{
    JobMatch, JobOrder, JobPlacement, JobQuery, JobRecord, JobSource, JobStatus, QueueRecord, StateErrorKind,
    StatePort, StateWrite,
};
use bw_core::response::ProbeResponse;
use bw_core::time::Timestamp;
use bw_store_sqlite::SqliteStore;
use refinery::Target;
use rusqlite::functions::FunctionFlags;
use rusqlite::{Connection, params};

mod embedded {
    refinery::embed_migrations!("migrations");
}

const BEFORE_RESPONSES: i32 = 16;

fn queue() -> QueueRecord {
    QueueRecord {
        id: QueueId::from_parts(1, 1),
        name: "Main".into(),
        max_active: 3,
        directory: None,
        is_paused: false,
        download_limit: None,
        position: 0,
    }
}

fn job() -> JobRecord {
    JobRecord {
        source: JobSource {
            name: "disk.iso".to_owned(),
            ..JobRecord::queued(
                JobId::from_parts(1, 1),
                queue().id,
                Locator::parse("https://example.com/disk.iso").expect("URL"),
            )
            .source
        },
        status: JobStatus {
            created_at: Timestamp(1),
            ..JobRecord::queued(
                JobId::from_parts(1, 1),
                queue().id,
                Locator::parse("https://example.com/disk.iso").expect("URL"),
            )
            .status
        },
        placement: JobPlacement {
            category: bw_core::category::OTHER.to_owned(),
            ..JobRecord::queued(
                JobId::from_parts(1, 1),
                queue().id,
                Locator::parse("https://example.com/disk.iso").expect("URL"),
            )
            .placement
        },
        ..JobRecord::queued(
            JobId::from_parts(1, 1),
            queue().id,
            Locator::parse("https://example.com/disk.iso").expect("URL"),
        )
    }
}

fn raw(path: &std::path::Path) -> Connection {
    let connection = Connection::open(path).expect("raw open");
    connection
        .create_scalar_function("bw_search_words", 2, FunctionFlags::SQLITE_UTF8, |_| {
            Ok(String::new())
        })
        .expect("search words");
    connection
}

#[tokio::test]
async fn a_corrupt_response_fails_only_its_own_read() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("bitwire.db");
    let store = SqliteStore::open(&path).expect("open");
    let id = job().id;
    let response = ProbeResponse::capture(200, [("content-type", &b"text/plain"[..])]);
    let writes = vec![
        StateWrite::PutQueue(queue()),
        StateWrite::put_job(job()),
        StateWrite::PutLastResponse { job: id, response },
    ];
    store.commit(writes).await.expect("commit");
    raw(&path)
        .execute(
            "UPDATE job_responses SET response = 'not json' WHERE job_id = ?1",
            [id.to_string()],
        )
        .expect("damage");

    assert_eq!(store.jobs(None).await.expect("list").len(), 1, "the list reads");
    assert!(store.job(id).await.expect("read").is_some(), "the job reads");
    let found = store.find_jobs(&everything()).await.expect("find");
    assert_eq!(found.jobs.len(), 1, "a search reads");
    let error = store.last_response(id).await.expect_err("damaged");
    assert_eq!(error.kind, StateErrorKind::Corrupt);
}

#[tokio::test]
async fn a_job_stored_before_responses_were_kept_reads_without_one() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("bitwire.db");
    let mut connection = raw(&path);
    embedded::migrations::runner()
        .set_target(Target::Version(BEFORE_RESPONSES))
        .run(&mut connection)
        .expect("the schema before responses");
    let queue = queue().id.to_string();
    connection
        .execute(
            "INSERT INTO queues (id, name, max_active) VALUES (?1, 'Main', 3)",
            [&queue],
        )
        .expect("queue");
    connection
        .execute(
            "INSERT INTO jobs (id, queue_id, name, input, state, created_at)
             VALUES (?1, ?2, 'a.bin', 'https://example.com/a.bin', 'queued', 0)",
            params![JobId::from_parts(1, 1).to_string(), queue],
        )
        .expect("job");
    drop(connection);

    let store = SqliteStore::open(&path).expect("migrate");

    let read = store.last_response(JobId::from_parts(1, 1)).await;
    assert_eq!(read.expect("read"), None);
}

fn everything() -> JobQuery {
    JobQuery {
        filter: JobMatch::default(),
        order: JobOrder::default(),
        after: None,
        limit: 100,
    }
}
