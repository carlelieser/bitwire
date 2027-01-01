use bw_core::bounded::{Message, OriginText};
use bw_core::ids::{JobId, QueueId};
use bw_core::job::{Failure, JobErrorKind, State};
use bw_core::ports::{
    AuthChallenge, AuthScheme, FailureDetail, JobErrors, JobRecord, JobStatus, RecordedFailure, StatePort,
};
use bw_store_sqlite::SqliteStore;
use rusqlite::Connection;

use crate::support;

const QUEUE: QueueId = QueueId::from_parts(1, 1);
const JOB: JobId = JobId::from_parts(1, 1);

async fn round_trip(failure: Option<RecordedFailure>) -> Option<RecordedFailure> {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("bitwire.db");
    let store = SqliteStore::open(&path).expect("open");
    let failed = JobRecord {
        status: JobStatus {
            state: State::Failed(Failure {
                kind: JobErrorKind::AuthRequired,
                failed_step: None,
            }),
            ..support::job(JOB, QUEUE).status
        },
        errors: JobErrors {
            failure: failure,
            ..support::job(JOB, QUEUE).errors
        },
        ..support::job(JOB, QUEUE)
    };
    support::filled(&store, &[QUEUE], &[failed]).await;
    drop(store);
    let reopened = SqliteStore::open(&path).expect("reopen");
    reopened
        .job(JOB)
        .await
        .expect("readable")
        .expect("present")
        .errors.failure
}

#[tokio::test]
async fn no_recorded_failure_reads_back_as_none() {
    assert_eq!(round_trip(None).await, None);
}

#[tokio::test]
async fn a_recorded_failure_reads_back_whole() {
    let failure = RecordedFailure {
        message: Message::cut("example.com asked for a sign-in"),
        detail: Some(FailureDetail::SignInNeeded),
        challenge: Some(AuthChallenge {
            origin: OriginText::cut("https://example.com"),
            schemes: vec![AuthScheme::Basic],
            realm: Some("files".to_owned()),
        }),
        retry_kind: None,
        http_status: None,
    };

    assert_eq!(round_trip(Some(failure.clone())).await, Some(failure));
}

#[tokio::test]
async fn a_failure_that_set_a_retry_wait_reads_back_with_its_kind() {
    let failure = RecordedFailure {
        detail: Some(FailureDetail::ProxyNotSet),
        retry_kind: Some(JobErrorKind::Network),
        ..RecordedFailure::said(Message::cut("the manual proxy has no host or port"))
    };

    assert_eq!(round_trip(Some(failure.clone())).await, Some(failure));
}

#[tokio::test]
async fn a_failure_with_an_http_status_reads_back_with_it() {
    let failure = RecordedFailure {
        http_status: Some(403),
        ..RecordedFailure::said(Message::cut("example.com answered 403 Forbidden"))
    };

    assert_eq!(round_trip(Some(failure.clone())).await, Some(failure));
}

#[tokio::test]
async fn a_row_with_no_message_but_a_stray_http_status_reads_with_no_failure() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("bitwire.db");
    let store = SqliteStore::open(&path).expect("open");
    let failed = JobRecord {
        errors: JobErrors {
            failure: Some(RecordedFailure {
                http_status: Some(403),
                ..RecordedFailure::said(Message::cut("example.com answered 403 Forbidden"))
            }),
            ..support::job(JOB, QUEUE).errors
        },
        ..support::job(JOB, QUEUE)
    };
    support::filled(&store, &[QUEUE], &[failed]).await;
    let connection = Connection::open(&path).expect("raw open");
    connection
        .execute(
            "UPDATE jobs SET error_message = NULL WHERE id = ?1",
            [JOB.to_string()],
        )
        .expect("leave the status stray");

    let read = store.job(JOB).await.expect("readable").expect("present");

    assert_eq!(read.errors.failure, None);
}

#[tokio::test]
async fn a_row_with_no_message_but_a_stray_detail_reads_with_no_failure() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("bitwire.db");
    let store = SqliteStore::open(&path).expect("open");
    let failed = JobRecord {
        errors: JobErrors {
            failure: Some(RecordedFailure {
                detail: Some(FailureDetail::CredentialsUnavailable),
                ..RecordedFailure::said(Message::cut("the credential store could not be reached"))
            }),
            ..support::job(JOB, QUEUE).errors
        },
        ..support::job(JOB, QUEUE)
    };
    support::filled(&store, &[QUEUE], &[failed]).await;
    let connection = Connection::open(&path).expect("raw open");
    connection
        .execute(
            "UPDATE jobs SET error_message = NULL WHERE id = ?1",
            [JOB.to_string()],
        )
        .expect("leave the detail stray");

    let read = store.job(JOB).await.expect("readable").expect("present");

    assert_eq!(read.errors.failure, None);
}
