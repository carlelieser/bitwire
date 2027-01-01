use crate::support::records::record;
use bw_core::api::commands::{ConnectionStatus, ConnectionView};
use bw_core::api::job::{JobState, JobView, ListParams};
use bw_core::bounded::{Label, Message};
use bw_core::checksum::{Algorithm, Checksum, ChecksumOrigin, ChecksumScope, Digest};
use bw_core::job::{Failure, JobErrorKind, PauseReason, State};
use bw_core::ports::{
    DiskFull, FailureDetail, JobContent, JobErrors, JobRecord, JobScheduling, JobSource, JobStatus,
    RecordedFailure,
};
use bw_core::time::Timestamp;
use serde_json::json;

fn view(job: &JobRecord) -> JobView {
    JobView::new(job, |_| true)
}

#[test]
fn a_paused_job_names_its_reason_in_camel_case() {
    let paused = State::Paused {
        reason: PauseReason::DiskFull,
        resume_step: None,
    };

    let wire = serde_json::to_value(view(&record(paused))).expect("serializes");

    assert_eq!(wire["state"], "paused");
    assert_eq!(wire["pausedReason"], "disk_full");
    assert_eq!(wire["completedBytes"], 4);
    assert!(wire.get("error").is_none(), "a paused job has no error");
}

#[test]
fn a_full_disk_pause_carries_the_volume_and_the_room_it_needs() {
    let paused = State::Paused {
        reason: PauseReason::DiskFull,
        resume_step: None,
    };
    let job = JobRecord {
        errors: JobErrors {
            disk_full: Some(DiskFull::on(Label::cut("Backup"), Some(6))),
            ..record(paused).errors
        },
        ..record(paused)
    };

    let wire = serde_json::to_value(view(&job)).expect("serializes");

    assert_eq!(wire["diskFull"], json!({ "volume": "Backup", "neededBytes": 6 }));
}

#[test]
fn a_full_disk_pause_without_a_known_shortfall_names_only_the_volume() {
    let paused = State::Paused {
        reason: PauseReason::DiskFull,
        resume_step: None,
    };
    let job = JobRecord {
        errors: JobErrors {
            disk_full: Some(DiskFull::on(Label::cut("Backup"), None)),
            ..record(paused).errors
        },
        ..record(paused)
    };

    let wire = serde_json::to_value(view(&job)).expect("serializes");

    assert_eq!(wire["diskFull"], json!({ "volume": "Backup" }));
}

#[test]
fn a_pause_without_a_shortfall_has_no_disk_full_field() {
    let paused = State::Paused {
        reason: PauseReason::DiskFull,
        resume_step: None,
    };

    let wire = serde_json::to_value(view(&record(paused))).expect("serializes");

    assert!(wire.get("diskFull").is_none(), "{wire}");
}

#[test]
fn a_failed_job_carries_its_error_kind() {
    let failed = State::Failed(Failure {
        kind: JobErrorKind::LinkExpired,
        failed_step: None,
    });

    let wire = serde_json::to_value(view(&record(failed))).expect("serializes");

    assert_eq!(wire["state"], "failed");
    assert_eq!(wire["error"], json!({ "kind": "link_expired" }));
}

#[test]
fn a_failed_job_carries_the_engine_message() {
    let failed = State::Failed(Failure {
        kind: JobErrorKind::HttpStatus,
        failed_step: None,
    });
    let job = JobRecord {
        errors: JobErrors {
            failure: Some(RecordedFailure::said(Message::cut("example.com answered 500"))),
            ..record(failed).errors
        },
        source: JobSource {
            context_revision: 0,
            ..record(failed).source
        },
        ..record(failed)
    };

    let wire = serde_json::to_value(view(&job)).expect("serializes");

    assert_eq!(
        wire["error"],
        json!({ "kind": "http_status", "message": "example.com answered 500" })
    );
}

#[test]
fn a_forbidden_and_a_gone_answer_both_carry_their_http_status() {
    for (status, message) in [
        (403u16, "example.com answered 403 Forbidden"),
        (410, "example.com answered 410 Gone"),
    ] {
        let failed = State::Failed(Failure {
            kind: JobErrorKind::LinkExpired,
            failed_step: None,
        });
        let job = JobRecord {
            errors: JobErrors {
                failure: Some(RecordedFailure {
                    http_status: Some(status),
                    ..RecordedFailure::said(Message::cut(message))
                }),
                ..record(failed).errors
            },
            source: JobSource {
                context_revision: 0,
                ..record(failed).source
            },
            ..record(failed)
        };

        let wire = serde_json::to_value(view(&job)).expect("serializes");

        assert_eq!(
            wire["error"],
            json!({ "kind": "link_expired", "message": message, "httpStatus": status }),
            "status {status}"
        );
    }
}

#[test]
fn a_failure_from_no_http_response_carries_no_http_status() {
    let failed = State::Failed(Failure {
        kind: JobErrorKind::Network,
        failed_step: None,
    });
    let job = JobRecord {
        errors: JobErrors {
            failure: Some(RecordedFailure::said(Message::cut(
                "request to example.com failed: reset",
            ))),
            ..record(failed).errors
        },
        source: JobSource {
            context_revision: 0,
            ..record(failed).source
        },
        ..record(failed)
    };

    let wire = serde_json::to_value(view(&job)).expect("serializes");

    assert_eq!(
        wire["error"],
        json!({ "kind": "network", "message": "request to example.com failed: reset" })
    );
    assert!(wire["error"].get("httpStatus").is_none());
}

#[test]
fn a_failed_job_carries_the_detail_of_its_failure() {
    let failed = State::Failed(Failure {
        kind: JobErrorKind::Storage,
        failed_step: None,
    });
    let job = JobRecord {
        errors: JobErrors {
            failure: Some(RecordedFailure {
                detail: Some(FailureDetail::CredentialsUnavailable),
                ..RecordedFailure::said(Message::cut("the credential store could not be reached: locked"))
            }),
            ..record(failed).errors
        },
        source: JobSource {
            context_revision: 0,
            ..record(failed).source
        },
        ..record(failed)
    };

    let wire = serde_json::to_value(view(&job)).expect("serializes");

    assert_eq!(wire["error"]["kind"], "storage");
    assert_eq!(wire["error"]["detail"], "credentials_unavailable");
}

#[test]
fn a_probed_job_reports_its_type_and_range_support() {
    let job = JobRecord {
        content: JobContent {
            mime: Some(Label::cut("application/x-iso9660-image")),
            has_ranges: Some(false),
            ..record(State::Active).content
        },
        ..record(State::Active)
    };

    let wire = serde_json::to_value(view(&job)).expect("serializes");
    let unprobed = serde_json::to_value(view(&record(State::Queued))).expect("serializes");

    assert_eq!(wire["mime"], "application/x-iso9660-image");
    assert_eq!(wire["hasRanges"], false);
    assert!(
        unprobed.get("hasRanges").is_none(),
        "an unprobed job claims range support"
    );
}

#[test]
fn a_running_job_says_when_its_run_began_and_how_long_it_ran_before() {
    let job = JobRecord {
        status: JobStatus {
            started_at: Some(Timestamp(1_700_000_100)),
            elapsed_seconds: 42,
            ..record(State::Active).status
        },
        ..record(State::Active)
    };

    let wire = serde_json::to_value(view(&job)).expect("serializes");

    assert_eq!(wire["startedAt"], 1_700_000_100);
    assert_eq!(wire["elapsedSeconds"], 42);
}

#[test]
fn a_waiting_job_says_when_its_next_attempt_starts() {
    let job = JobRecord {
        scheduling: JobScheduling {
            retry_at: Some(Timestamp(1_700_000_030)),
            ..record(State::Waiting).scheduling
        },
        ..record(State::Waiting)
    };

    let wire = serde_json::to_value(view(&job)).expect("serializes");

    assert_eq!(wire["retryAt"], 1_700_000_030);
}

#[test]
fn a_job_that_is_not_waiting_has_no_retry_time() {
    let stale = JobRecord {
        scheduling: JobScheduling {
            retry_at: Some(Timestamp(1_700_000_030)),
            ..record(State::Active).scheduling
        },
        ..record(State::Active)
    };

    let wire = serde_json::to_value(view(&stale)).expect("serializes");

    assert!(wire.get("retryAt").is_none(), "{wire}");
}

#[test]
fn a_connection_names_its_host() {
    let connection = ConnectionView {
        status: ConnectionStatus::Retrying,
        host: Some("example.com:8443".to_owned()),
        remaining: [10, 20],
        bytes_per_second: 5,
        is_racer: false,
        retries: 2,
    };

    let wire = serde_json::to_value(connection).expect("serializes");

    assert_eq!(wire["host"], "example.com:8443");
    assert_eq!(wire["remaining"], json!([10, 20]));
    assert_eq!(wire["retries"], 2);
    assert_eq!(wire["status"], "retrying");
}

#[test]
fn a_stalled_connection_says_so() {
    let wire = serde_json::to_value(ConnectionStatus::Stalled).expect("serializes");

    assert_eq!(wire, "stalled");
}

#[test]
fn list_params_may_be_empty() {
    let params: ListParams = serde_json::from_value(json!({})).expect("deserializes");

    assert_eq!(params, ListParams::default());
}

#[test]
fn connection_counts_are_in_camel_case_and_absent_when_unknown() {
    let counted = JobView {
        target_connections: Some(6),
        host_connection_limit: Some(8),
        ..view(&record(State::Active))
    };

    let wire = serde_json::to_value(counted).expect("serializes");
    let plain = serde_json::to_value(view(&record(State::Active))).expect("serializes");

    assert_eq!(wire["targetConnections"], 6);
    assert_eq!(wire["hostConnectionLimit"], 8);
    assert!(plain.get("targetConnections").is_none(), "{plain}");
    assert!(plain.get("hostConnectionLimit").is_none(), "{plain}");
}

#[test]
fn a_states_name_is_its_wire_name() {
    let states = [
        JobState::Queued,
        JobState::Starting,
        JobState::Resolving,
        JobState::Active,
        JobState::Waiting,
        JobState::Verifying,
        JobState::PostProcessing,
        JobState::Complete,
        JobState::Failed,
        JobState::Paused,
    ];

    for state in states {
        assert_eq!(serde_json::to_value(state).expect("JSON"), state.name());
    }
}

fn piece(expected: &str, actual: &str) -> Checksum {
    Checksum {
        scope: ChecksumScope::Range(0..4),
        actual: Some(Digest::from_hex(actual).expect("hex")),
        ..Checksum::whole_file(Algorithm::Md5, expected, ChecksumOrigin::Header).expect("checksum")
    }
}

#[test]
fn a_failed_content_digest_shows_as_a_mismatch_of_its_byte_range() {
    let mut job = record(State::Queued);
    job.content.checksums = vec![piece(&"0".repeat(32), &"1".repeat(32))];

    let wire = serde_json::to_value(view(&job)).expect("serializes");

    assert_eq!(wire["checksums"][0]["status"], "mismatch");
    assert_eq!(wire["checksums"][0]["range"], json!([0, 4]));
}

#[test]
fn a_job_that_ignores_content_digests_shows_its_pieces_as_ignored_and_the_file_as_it_is() {
    let mut job = record(State::Queued);
    let whole =
        Checksum::whole_file(Algorithm::Md5, &"2".repeat(32), ChecksumOrigin::User).expect("checksum");
    job.content.checksums = vec![whole, piece(&"0".repeat(32), &"1".repeat(32))];
    job.content.ignores_content_digest = true;

    let wire = serde_json::to_value(view(&job)).expect("serializes");

    assert_eq!(wire["checksums"][0]["status"], "unverified");
    assert!(wire["checksums"][0].get("range").is_none(), "{wire}");
    assert_eq!(wire["checksums"][1]["status"], "ignored");
}
