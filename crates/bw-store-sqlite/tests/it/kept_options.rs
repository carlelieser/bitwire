//! A job's options JSON over a save: a key this version does not read is
//! kept, whether the save rewrites the whole row or only a checkpoint's
//! columns, a key it reads follows the record, and a ratio limit stays
//! within its bound.

use std::path::Path;

use bw_core::ids::{JobId, QueueId};
use bw_core::ports::{JobRecord, StatePort, StateWrite};
use bw_core::torrent::{Ratio, SeedLimit, SwarmOptions};
use bw_store_sqlite::SqliteStore;
use rusqlite::Connection;
use serde_json::Value;

use crate::support::{filled, job};

const QUEUE: QueueId = QueueId::from_parts(1, 1);
const JOB: JobId = JobId::from_parts(1, 1);

fn options(path: &Path) -> Value {
    let connection = Connection::open(path).expect("raw open");
    let text: String = connection
        .query_row(
            "SELECT options FROM jobs WHERE id = ?1",
            [JOB.to_string()],
            |row| row.get(0),
        )
        .expect("options");
    serde_json::from_str(&text).expect("JSON")
}

fn store_later_options(path: &Path) {
    let later = r#"{"conflict":"rename","maxConnections":9,"later":{"a":[1,null]}}"#;
    let connection = Connection::open(path).expect("raw open");
    connection
        .execute(
            "UPDATE jobs SET options = ?1 WHERE id = ?2",
            [later, &JOB.to_string()],
        )
        .expect("store a later version's options");
}

#[tokio::test]
async fn a_key_this_version_does_not_read_outlives_a_save() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("bitwire.db");
    let store = SqliteStore::open(&path).expect("open");
    filled(&store, &[QUEUE], &[job(JOB, QUEUE)]).await;
    let saves = [
        JobRecord {
            completed_bytes: 5,
            ..job(JOB, QUEUE)
        },
        JobRecord {
            name: "b.iso".to_owned(),
            ..job(JOB, QUEUE)
        },
    ];
    for save in saves {
        store_later_options(&path);

        store.commit(vec![StateWrite::put_job(save)]).await.expect("save");

        let saved = options(&path);
        assert_eq!(saved["later"], serde_json::json!({"a": [1, null]}), "{saved}");
        assert_eq!(saved.get("maxConnections"), None, "a cleared key went: {saved}");
    }
}

#[tokio::test]
async fn a_ratio_limit_is_stored_within_its_bound() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("bitwire.db");
    let store = SqliteStore::open(&path).expect("open");
    let unbounded = JobRecord {
        swarm: SwarmOptions {
            seed_ratio: SeedLimit::At(Ratio::from_thousandths(u32::MAX)),
            ..SwarmOptions::default()
        },
        ..job(JOB, QUEUE)
    };
    filled(&store, &[QUEUE], &[unbounded]).await;

    let read = store.job(JOB).await.expect("readable").expect("present");

    assert_eq!(read.swarm.seed_ratio, SeedLimit::At(Ratio::MAX));
    let connection = Connection::open(&path).expect("raw open");
    connection
        .execute(
            r#"UPDATE jobs SET options = '{"seedRatio":100001}' WHERE id = ?1"#,
            [JOB.to_string()],
        )
        .expect("store a ratio past the bound");
    let damaged = store.job(JOB).await.map_err(|error| error.kind);
    assert_eq!(damaged, Err(bw_core::ports::StateErrorKind::Corrupt));
}
