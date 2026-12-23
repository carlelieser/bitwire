//! A job keeps the names of the texts cut as they were stored, with its
//! options; a name a later version wrote is left out, and a job stored
//! before has none.

use bw_core::ids::{JobId, QueueId};
use bw_core::ports::{JobRecord, StatePort, StateWrite};
use bw_core::text_bounds::JobText;
use bw_store_sqlite::SqliteStore;
use rusqlite::Connection;

use crate::support;

const QUEUE: QueueId = QueueId::from_parts(1, 1);
const JOB: JobId = JobId::from_parts(1, 1);

#[tokio::test]
async fn the_cut_texts_are_kept_and_a_name_this_version_does_not_know_left_out() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("bitwire.db");
    let store = SqliteStore::open(&path).expect("open");
    let cut = JobRecord {
        truncated: vec![JobText::Mime, JobText::ErrorMessage],
        ..support::job(JOB, QUEUE)
    };
    support::filled(&store, &[QUEUE], &[cut]).await;
    let read = store.job(JOB).await.expect("readable").expect("present");
    let connection = Connection::open(&path).expect("raw open");
    let later = r#"{"conflict":"rename","truncated":["mime","aTextOfALaterVersion"]}"#;
    connection
        .execute(
            "UPDATE jobs SET options = ?1 WHERE id = ?2",
            [later, &JOB.to_string()],
        )
        .expect("store a later version's options");
    drop(connection);

    let known = store.job(JOB).await.expect("readable").expect("present");
    store
        .commit(vec![StateWrite::put_job(support::job(JOB, QUEUE))])
        .await
        .expect("save");
    let none = store.job(JOB).await.expect("readable").expect("present");

    assert_eq!(read.truncated, [JobText::Mime, JobText::ErrorMessage]);
    assert_eq!(known.truncated, [JobText::Mime]);
    assert_eq!(none.truncated, []);
}
