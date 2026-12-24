use bw_core::ids::{JobId, QueueId};
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::ports::{JobMatch, JobOrder, JobQuery, JobRecord, QueueRecord, StatePort, StateWrite};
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

/// Every file of the database, the write-ahead log included, as one buffer.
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

/// A queued job whose name and URL hold `secret`.
fn queued(queue: QueueId, secret: &str) -> JobRecord {
    JobRecord {
        id: JobId::from_parts(1, 1),
        queue,
        name: format!("{secret}.zip"),
        input: Locator::parse(&format!("https://example.com/{secret}.zip")).expect("URL"),
        state: State::Queued,
        directory: None,
        total_bytes: None,
        completed_bytes: 0,
        created_at: Timestamp(1),
        completed_at: None,
        completion: None,
        ages_from: None,
        ageing_at: None,
        error_message: None,
        error_detail: None,
        error_challenge: None,
        context_revision: 0,
        disk_full: None,
        mime: None,
        has_ranges: None,
        started_at: None,
        retry_at: None,
        elapsed_seconds: 0,
        position: 0,
        checksums: Vec::new(),
        mismatch_restarts: 0,
        max_connections: None,
        download_limit: None,
        ignores_content_digest: false,
        has_seen_content_digest: false,
        category: bw_core::category::OTHER.to_owned(),
        is_category_chosen: false,
        is_folder_by_category: false,
        folder_kept: None,
        is_file_replaced: false,
        seeding: None,
        swarm: Default::default(),
        conflict: Default::default(),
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
