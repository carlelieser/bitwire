use bw_core::ids::{JobId, QueueId};
use bw_core::locator::Locator;
use bw_core::ports::{
    JobMatch, JobOrder, JobPlacement, JobQuery, JobRecord, JobSource, JobStatus, QueueRecord, StatePort,
    StateWrite,
};
use bw_core::search::SearchText;
use bw_core::time::Timestamp;
use bw_store_sqlite::SqliteStore;

fn main_queue() -> QueueRecord {
    QueueRecord {
        id: QueueId::from_parts(1, 1),
        name: "Main".into(),
        max_active: 3,
        directory: None,
        is_paused: false,
        position: 0,
        download_limit: None,
    }
}

fn database_bytes(dir: &std::path::Path) -> Vec<u8> {
    let mut bytes = Vec::new();
    for entry in std::fs::read_dir(dir).expect("read dir") {
        let path = entry.expect("entry").path();
        if path.to_string_lossy().contains("bitwire.db") {
            bytes.extend(std::fs::read(&path).expect("read"));
        }
    }
    bytes
}

fn contains(haystack: &[u8], needle: &str) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle.as_bytes())
}

fn queued(queue: QueueId, secret: &str) -> JobRecord {
    JobRecord {
        source: JobSource {
            name: format!("{secret}.zip"),
            ..JobRecord::queued(
                JobId::from_parts(1, 1),
                queue,
                Locator::parse(&format!("https://example.com/{secret}.zip")).expect("URL"),
            )
            .source
        },
        status: JobStatus {
            created_at: Timestamp(1),
            ..JobRecord::queued(
                JobId::from_parts(1, 1),
                queue,
                Locator::parse(&format!("https://example.com/{secret}.zip")).expect("URL"),
            )
            .status
        },
        placement: JobPlacement {
            category: bw_core::category::OTHER.to_owned(),
            ..JobRecord::queued(
                JobId::from_parts(1, 1),
                queue,
                Locator::parse(&format!("https://example.com/{secret}.zip")).expect("URL"),
            )
            .placement
        },
        ..JobRecord::queued(
            JobId::from_parts(1, 1),
            queue,
            Locator::parse(&format!("https://example.com/{secret}.zip")).expect("URL"),
        )
    }
}

#[tokio::test]
async fn a_purged_job_leaves_nothing_in_the_files() {
    let dir = tempfile::tempdir().expect("temp dir");
    let store = SqliteStore::open(&dir.path().join("bitwire.db")).expect("open");
    let queue = main_queue();
    let secret = "private-holiday-photos";
    let job = queued(queue.id, secret);
    let writes = vec![StateWrite::PutQueue(queue), StateWrite::put_job(job.clone())];
    store.commit(writes).await.expect("commit");
    store
        .commit(vec![StateWrite::DeleteJob(job.id)])
        .await
        .expect("delete");
    assert!(
        contains(&database_bytes(dir.path()), secret),
        "a plain delete leaves the words behind"
    );

    store.purge().await.expect("purge");

    assert_eq!(
        store.find_jobs(&searched(secret)).await.expect("find jobs").jobs,
        Vec::new()
    );
    assert!(!contains(&database_bytes(dir.path()), secret));
}

fn searched(text: &str) -> JobQuery {
    let filter = JobMatch {
        text: Some(SearchText::parse(text).expect("query within limits")),
        ..JobMatch::default()
    };
    JobQuery {
        filter,
        order: JobOrder::default(),
        after: None,
        limit: 10,
    }
}
