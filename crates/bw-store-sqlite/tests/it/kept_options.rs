use std::path::{Path, PathBuf};
use std::time::Duration;

use bw_core::bounded::Label;
use bw_core::category::FolderKept;
use bw_core::ids::{JobId, QueueId};
use bw_core::path::ConflictPolicy;
use bw_core::ports::{
    JobContent, JobLimits, JobPlacement, JobRecord, JobSource, JobTorrent, StatePort, StateWrite,
};
use bw_core::torrent::{Ratio, SeedLimit, Seeding, SwarmOptions};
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
            content: JobContent {
                completed_bytes: 5,
                ..job(JOB, QUEUE).content
            },
            ..job(JOB, QUEUE)
        },
        JobRecord {
            source: JobSource {
                name: "b.iso".to_owned(),
                ..job(JOB, QUEUE).source
            },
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

fn fully_set() -> JobRecord {
    JobRecord {
        placement: JobPlacement {
            directory: Some(PathBuf::from("/downloads/isos")),
            folder_kept: Some(FolderKept::too_long("documents")),
            is_file_replaced: true,
            conflict: ConflictPolicy::Overwrite.into(),
            ..job(JOB, QUEUE).placement
        },
        limits: JobLimits {
            max_connections: Some(3),
            download_limit: Some(64_000),
            ..job(JOB, QUEUE).limits
        },
        content: JobContent {
            mime: Some(cut_mime()),
            ..job(JOB, QUEUE).content
        },
        torrent: JobTorrent {
            seeding: Some(Seeding::Active),
            swarm: SwarmOptions {
                seed_ratio: SeedLimit::At(Ratio::from_thousandths(2_000)),
                seed_time: SeedLimit::At(Duration::from_secs(60)),
                upload_limit: Some(32_000),
                is_sequential: true,
            },
            ..job(JOB, QUEUE).torrent
        },
        ..job(JOB, QUEUE)
    }
}

/// Longer than its bound, so stored as cut.
fn cut_mime() -> Label {
    let mut mime = Label::cut("application/x-iso9660-image");
    mime.mark(true);
    mime
}

#[tokio::test]
async fn every_key_written_goes_once_the_record_clears_it() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("bitwire.db");
    let store = SqliteStore::open(&path).expect("open");
    filled(&store, &[QUEUE], &[fully_set()]).await;
    let written = options(&path);
    assert_eq!(
        written.as_object().map(serde_json::Map::len),
        Some(12),
        "{written}"
    );

    store
        .commit(vec![StateWrite::put_job(job(JOB, QUEUE))])
        .await
        .expect("save");

    let cleared = options(&path);
    let keys: Vec<&String> = cleared.as_object().expect("an object").keys().collect();
    assert_eq!(keys, ["conflict"], "only the key always written stays: {cleared}");
    let read = store.job(JOB).await.expect("readable").expect("present");
    assert_eq!(read, job(JOB, QUEUE));
}

#[tokio::test]
async fn a_ratio_limit_is_stored_and_read_within_its_bound() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("bitwire.db");
    let store = SqliteStore::open(&path).expect("open");
    let unbounded = JobRecord {
        torrent: JobTorrent {
            swarm: SwarmOptions {
                seed_ratio: SeedLimit::At(Ratio::from_thousandths(u32::MAX)),
                ..SwarmOptions::default()
            },
            ..job(JOB, QUEUE).torrent
        },
        ..job(JOB, QUEUE)
    };
    filled(&store, &[QUEUE], &[unbounded]).await;

    let read = store.job(JOB).await.expect("readable").expect("present");

    assert_eq!(read.torrent.swarm.seed_ratio, SeedLimit::At(Ratio::MAX));
    let connection = Connection::open(&path).expect("raw open");
    for stored in ["100001", "18446744073709551615"] {
        connection
            .execute(
                "UPDATE jobs SET options = ?1 WHERE id = ?2",
                [format!(r#"{{"seedRatio":{stored}}}"#), JOB.to_string()],
            )
            .expect("store a ratio past the bound");

        let read = store.job(JOB).await.expect("readable").expect("present");

        assert_eq!(
            read.torrent.swarm.seed_ratio,
            SeedLimit::At(Ratio::MAX),
            "{stored} reads as 100"
        );
    }
}

#[tokio::test]
async fn an_unknown_key_outlives_a_save_that_changes_another_option() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("bitwire.db");
    let store = SqliteStore::open(&path).expect("open");
    filled(&store, &[QUEUE], &[job(JOB, QUEUE)]).await;
    store_later_options(&path);
    let changed = JobRecord {
        limits: JobLimits {
            download_limit: Some(48_000),
            ..job(JOB, QUEUE).limits
        },
        torrent: JobTorrent {
            swarm: SwarmOptions {
                upload_limit: Some(16_000),
                ..SwarmOptions::default()
            },
            ..job(JOB, QUEUE).torrent
        },
        ..job(JOB, QUEUE)
    };

    store
        .commit(vec![StateWrite::put_job(changed)])
        .await
        .expect("save");

    let saved = options(&path);
    assert_eq!(saved["later"], serde_json::json!({"a": [1, null]}), "{saved}");
    assert_eq!(saved["downloadLimit"], 48_000, "{saved}");
    assert_eq!(saved["uploadLimit"], 16_000, "{saved}");
}
