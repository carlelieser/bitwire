//! A stored value that no longer decodes fails its read as corrupt, and the
//! error names the table, the column, and the job where it has one, never
//! the value, which can hold a header, a sign-in name, or a file's name
//! (FEATURES F-7.3).

use bw_core::add_key::AddKey;
use bw_core::ids::{JobId, QueueId};
use bw_core::ports::{
    HistoryCut, JobMatch, JobOrder, JobQuery, PluginStatePort, SortBy, StateError, StateErrorKind, StatePort,
    StateWrite,
};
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
    Jobs,
    Counts,
    History,
    JobIds,
    JobIdsByState,
    Plugins,
    Torrent,
    TorrentProgress,
    HeldKeys,
}

/// An add key a damaged row holds, so the read selects it.
const KEY: &str = "0123456789abcdef0123456789abcdef";

/// A plugin row whose columns are whole, for a case to damage one.
macro_rules! plugin {
    ($id:literal, $disabled:literal, $grants:literal) => {
        concat!(
            "INSERT INTO plugins (id, version, manifest, digest, package, is_verified, disabled, grants, settings, installed_at, updated_at) VALUES (",
            $id, ", '1', '{}', 'd', x'00', 1, ", $disabled, ", ", $grants, ", '{}', 1, 1)"
        )
    };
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
    (
        "INSERT INTO removal_work (job_id, kind, path) VALUES (?1, 'trash', '/x')",
        Read::RemovalWork,
        "removal_work.job_id",
    ),
    ("UPDATE jobs SET id = ?1", Read::Jobs, "jobs.id"),
    ("UPDATE jobs SET queue_id = ?1", Read::Job, "jobs.queue_id"),
    ("UPDATE jobs SET queue_id = ?1", Read::Counts, "jobs.queue_id"),
    ("UPDATE jobs SET state = ?1", Read::Counts, "jobs.state"),
    (
        "UPDATE jobs SET state = 'complete', completion_seq = 1, ages_from = NULL, id = ?1",
        Read::History,
        "jobs.id",
    ),
    ("UPDATE jobs SET id = ?1", Read::JobIds, "jobs.id"),
    ("UPDATE jobs SET state = ?1", Read::JobIdsByState, "jobs.state"),
    (
        "INSERT INTO checksums (job_id, position, algorithm, expected, scope, origin, resource_id) VALUES ('{job}', 0, 'sha256', x'00', 'whole', 'user', ?1)",
        Read::JobsByIds,
        "checksums.resource_id",
    ),
    (
        "INSERT INTO checksums (job_id, position, algorithm, expected, scope, origin, resource_id) VALUES ('{job}', 0, 'sha256', x'00', 'whole', 'user', ?1)",
        Read::Job,
        "checksums.resource_id",
    ),
    (plugin!("?1", "NULL", "''"), Read::Plugins, "plugins.id"),
    (
        plugin!("'a.plugin'", "?1", "''"),
        Read::Plugins,
        "plugins.disabled",
    ),
    (
        plugin!("'a.plugin'", "NULL", "?1"),
        Read::Plugins,
        "plugins.grants",
    ),
    ("UPDATE queues SET id = ?1", Read::Queues, "queues.id"),
    (
        "INSERT INTO resources (id, job_id, name, validator) VALUES (?1, '{job}', 'a', NULL)",
        Read::Resources,
        "resources.id",
    ),
    (
        "INSERT INTO torrents (job_id, kind, metainfo, magnet, placed, priorities) VALUES ('{job}', ?1, x'00', NULL, x'', x'')",
        Read::Torrent,
        "torrents.kind",
    ),
    (
        "INSERT INTO torrents (job_id, kind, metainfo, magnet, placed, priorities) VALUES ('{job}', NULL, NULL, NULL, CAST(x'ff' || ?1 AS BLOB), x'')",
        Read::Torrent,
        "torrents.placed",
    ),
    (
        "INSERT INTO torrents (job_id, kind, metainfo, magnet, placed, priorities) VALUES ('{job}', NULL, NULL, NULL, x'', CAST(?1 AS BLOB))",
        Read::Torrent,
        "torrents.priorities",
    ),
    (
        "INSERT INTO torrent_progress (job_id, pieces, have, uploaded, downloaded, seeded_for_ms) VALUES ('{job}', 3, CAST(?1 AS BLOB), 0, 0, 0)",
        Read::TorrentProgress,
        "torrent_progress.have",
    ),
    (
        "UPDATE jobs SET add_key = '0123456789abcdef0123456789abcdef', add_fingerprint = x'00', id = ?1",
        Read::HeldKeys,
        "jobs.id",
    ),
    (
        "UPDATE jobs SET add_key = '0123456789abcdef0123456789abcdef', add_fingerprint = CAST(?1 AS BLOB)",
        Read::HeldKeys,
        "jobs.add_fingerprint",
    ),
];

/// A page of every job, in `by`.
fn every_job(by: SortBy) -> JobQuery {
    JobQuery {
        filter: JobMatch::default(),
        order: JobOrder {
            by,
            ..JobOrder::default()
        },
        after: None,
        limit: 10,
    }
}

fn raw(path: &std::path::Path) -> Connection {
    let connection = Connection::open(path).expect("raw open");
    // Damage that breaks a reference, such as a job's queue, is damage too.
    connection
        .execute_batch("PRAGMA foreign_keys = OFF;")
        .expect("foreign keys off");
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
        Read::Jobs => store.jobs(None).await.map(drop),
        Read::Counts => store.job_counts().await.map(drop),
        Read::History => store.history(HistoryCut::Unaged).await.map(drop),
        Read::JobIds => store.list_job_ids(&every_job(SortBy::Id)).await.map(drop),
        Read::JobIdsByState => store.list_job_ids(&every_job(SortBy::State)).await.map(drop),
        Read::Plugins => store.plugins().await.map(drop),
        Read::Torrent => store.torrent(id).await.map(drop),
        Read::TorrentProgress => store.torrent_progress(id).await.map(drop),
        Read::HeldKeys => {
            let key = AddKey::parse(KEY).expect("a key");
            store.held_keys(&[key]).await.map(drop)
        }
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

/// A job's own row names the job where its id reads, as its other stored
/// values do (A-123 S4).
#[tokio::test]
async fn a_value_of_a_jobs_row_names_the_job() {
    for column in ["queue_id", "input", "state", "options"] {
        let dir = tempfile::tempdir().expect("temp dir");
        let (store, id) = damaged(dir.path(), &format!("UPDATE jobs SET {column} = ?1")).await;

        let error = store.job(id).await.expect_err(column);

        assert!(error.to_string().contains(&id.to_string()), "{column}: {error}");
    }
}
