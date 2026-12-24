//! A stored value that no longer decodes fails its read as corrupt, and the
//! error names the table, the column, and the job where it has one, never
//! the value, which can hold a header, a sign-in name, or a file's name
//! (FEATURES F-7.3).

use bw_core::ids::{JobId, QueueId};
use bw_core::ports::{StateError, StateErrorKind, StatePort, StateWrite};
use bw_core::response::ProbeResponse;
use bw_store_sqlite::SqliteStore;
use rusqlite::Connection;
use rusqlite::functions::FunctionFlags;

use crate::support::{filled, job};

const SENTINEL: &str = "S3NT1NEL";

/// Which read meets the damaged value.
#[derive(Clone, Copy, Debug)]
enum Read {
    Job,
    JobsByIds,
    LastResponse,
    Log,
    Resources,
    HostProfile,
    Queues,
    RemovalWork,
}

/// Each stored value a read decodes: the damage, as SQL taking the bad
/// value as `?1` (`{job}` is the job's id), what reads it, and the column
/// the error names.
const CASES: &[(&str, Read, &str)] = &[
    ("UPDATE jobs SET state = ?1", Read::Job, "jobs.state"),
    ("UPDATE jobs SET input = ?1", Read::Job, "jobs.input"),
    ("UPDATE jobs SET options = ?1", Read::Job, "jobs.options"),
    (
        "UPDATE jobs SET error_detail = ?1",
        Read::Job,
        "jobs.error_detail",
    ),
    (
        "UPDATE jobs SET error_challenge = ?1",
        Read::Job,
        "jobs.error_challenge",
    ),
    (
        "INSERT INTO checksums (job_id, position, algorithm, expected, scope, origin) VALUES ('{job}', 0, 'sha256', x'00', ?1, 'user')",
        Read::JobsByIds,
        "checksums.scope",
    ),
    (
        "INSERT INTO checksums (job_id, position, algorithm, expected, scope, origin) VALUES ('{job}', 0, 'sha256', x'00', 'whole', ?1)",
        Read::JobsByIds,
        "checksums.origin",
    ),
    (
        "UPDATE job_responses SET response = ?1",
        Read::LastResponse,
        "job_responses.response",
    ),
    (
        "INSERT INTO events (at, kind, job_id, data) VALUES (1, 'added', '{job}', ?1)",
        Read::Log,
        "events.data",
    ),
    (
        "INSERT INTO resources (id, job_id, name, validator) VALUES ('{job}', '{job}', 'a', ?1)",
        Read::Resources,
        "resources.validator",
    ),
    (
        "INSERT INTO host_profiles (host, profile, updated_at) VALUES ('example.com', ?1, 1)",
        Read::HostProfile,
        "host_profiles.profile",
    ),
    ("UPDATE queues SET policy = ?1", Read::Queues, "queues.policy"),
    (
        "INSERT INTO removal_work (job_id, kind, path) VALUES ('{job}', ?1, '/x')",
        Read::RemovalWork,
        "removal_work.kind",
    ),
];

fn raw(path: &std::path::Path) -> Connection {
    let connection = Connection::open(path).expect("raw open");
    connection
        .create_scalar_function("bw_search_words", 2, FunctionFlags::SQLITE_UTF8, |_| {
            Ok(String::new())
        })
        .expect("search words");
    connection
}

/// A store at `path` with one job and its last response.
async fn stored(path: &std::path::Path) -> (SqliteStore, JobId) {
    let store = SqliteStore::open(path).expect("open");
    let queue = QueueId::from_parts(1, 1);
    let id = JobId::from_parts(1, 1);
    filled(&store, &[queue], &[job(id, queue)]).await;
    let response = ProbeResponse::capture(200, [("content-type", &b"text/plain"[..])]);
    let write = StateWrite::PutLastResponse { job: id, response };
    store.commit(vec![write]).await.expect("response");
    (store, id)
}

/// [`stored`], then `damage` done to it with a bad value holding the sentinel.
async fn damaged(dir: &std::path::Path, damage: &str) -> (SqliteStore, JobId) {
    let path = dir.join("bitwire.db");
    let (store, id) = stored(&path).await;
    let sql = damage.replace("{job}", &id.to_string());
    let value = format!("{{\"{SENTINEL}\": \"{SENTINEL}");
    raw(&path).execute(&sql, [value]).expect("damage");
    (store, id)
}

async fn read(store: &SqliteStore, id: JobId, read: Read) -> Result<(), StateError> {
    match read {
        Read::Job => store.job(id).await.map(drop),
        Read::JobsByIds => store.jobs_by_ids(&[id]).await.map(drop),
        Read::LastResponse => store.last_response(id).await.map(drop),
        Read::Log => store.job_log(id, None).await.map(drop),
        Read::Resources => store.resources(id).await.map(drop),
        Read::HostProfile => store.host_profile("example.com").await.map(drop),
        Read::Queues => store.queues().await.map(drop),
        Read::RemovalWork => store.removal_work(10).await.map(drop),
    }
}

#[tokio::test]
async fn a_value_that_does_not_decode_is_named_by_its_column_never_shown() {
    for &(damage, reading, column) in CASES {
        let dir = tempfile::tempdir().expect("temp dir");
        let (store, id) = damaged(dir.path(), damage).await;

        let error = read(&store, id, reading).await.expect_err(column);

        let text = error.to_string();
        assert_eq!(error.kind, StateErrorKind::Corrupt, "{column}: {text}");
        assert!(!text.contains(SENTINEL), "{column} shows its value: {text}");
        assert!(text.contains(column), "{column} is not named: {text}");
    }
}

#[tokio::test]
async fn a_value_of_a_job_names_the_job() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (store, id) = damaged(dir.path(), "UPDATE job_responses SET response = ?1").await;

    let error = store.last_response(id).await.expect_err("corrupt");

    assert!(error.to_string().contains(&id.to_string()), "{error}");
}

#[tokio::test]
async fn a_deleted_job_leaves_no_last_response() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("bitwire.db");
    let (store, id) = stored(&path).await;

    store
        .commit(vec![StateWrite::DeleteJob(id)])
        .await
        .expect("delete");

    let count = "SELECT count(*) FROM job_responses";
    let rows: i64 = raw(&path).query_row(count, [], |row| row.get(0)).expect("count");
    assert_eq!(rows, 0, "the last response outlives its job");
}
