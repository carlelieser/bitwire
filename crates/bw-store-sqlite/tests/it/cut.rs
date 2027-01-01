use bw_core::bounded::{Label, Message};
use bw_core::ids::{JobId, QueueId};
use bw_core::ports::{JobContent, JobErrors, JobRecord, RecordedFailure, StatePort};
use bw_core::text_bounds::{JobText, MAX_MESSAGE_BYTES};
use bw_store_sqlite::SqliteStore;
use rusqlite::Connection;

use crate::support;

const QUEUE: QueueId = QueueId::from_parts(1, 1);
const JOB: JobId = JobId::from_parts(1, 1);

fn rewrite(path: &std::path::Path, sql: &str, value: &str) {
    let connection = Connection::open(path).expect("raw open");
    connection
        .execute(sql, [value, &JOB.to_string()])
        .expect("rewrite the row");
}

#[tokio::test]
async fn a_cut_text_is_read_back_cut_and_a_name_this_version_does_not_know_left_out() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("bitwire.db");
    let store = SqliteStore::open(&path).expect("open");
    let cut = JobRecord {
        errors: JobErrors {
            failure: Some(RecordedFailure::said(Message::cut(
                "m".repeat(MAX_MESSAGE_BYTES + 1),
            ))),
            ..support::job(JOB, QUEUE).errors
        },
        content: JobContent {
            mime: Some(Label::cut("application/zip")),
            ..support::job(JOB, QUEUE).content
        },
        ..support::job(JOB, QUEUE)
    };
    support::filled(&store, &[QUEUE], &[cut]).await;
    let read = store.job(JOB).await.expect("readable").expect("present");
    let later = r#"{"conflict":"rename","cut":["mime","aTextOfALaterVersion"]}"#;
    rewrite(&path, "UPDATE jobs SET options = ?1 WHERE id = ?2", later);
    let known = store.job(JOB).await.expect("readable").expect("present");

    assert_eq!(read.cut_texts().names(), [JobText::ErrorMessage]);
    assert_eq!(
        read.failure_message().map(|message| message.len()),
        Some(MAX_MESSAGE_BYTES)
    );
    assert_eq!(known.cut_texts().names(), [JobText::Mime]);
}

#[tokio::test]
async fn a_reason_stored_before_the_bounds_is_cut_as_it_is_read() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("bitwire.db");
    let store = SqliteStore::open(&path).expect("open");
    let reason = JobRecord {
        errors: JobErrors {
            failure: Some(RecordedFailure::said(Message::cut("reset"))),
            ..support::job(JOB, QUEUE).errors
        },
        ..support::job(JOB, QUEUE)
    };
    support::filled(&store, &[QUEUE], &[reason]).await;
    let long = "m".repeat(2 * MAX_MESSAGE_BYTES);
    rewrite(&path, "UPDATE jobs SET error_message = ?1 WHERE id = ?2", &long);

    let read = store.job(JOB).await.expect("readable").expect("present");

    let message = read.errors.failure.expect("a reason").message;
    assert_eq!((message.len(), message.is_cut()), (MAX_MESSAGE_BYTES, true));
}
