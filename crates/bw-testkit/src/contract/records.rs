//! `StatePort` job records: every field and every state reads back exactly,
//! and jobs list in position order.

use bw_core::checksum::{Algorithm, Checksum, ChecksumOrigin, ChecksumScope, Digest};
use bw_core::ids::JobId;
use bw_core::job::{Failure, JobErrorKind, PauseReason, State, StepIndex};
use bw_core::ports::{DiskFull, StatePort, StateWrite};
use bw_core::time::Timestamp;

use super::state::{MAIN, OTHER, commit, job, queue};

/// Runs the cases; creates the queues the rest of the state suite uses.
pub async fn run(state: &dyn StatePort) {
    records_read_back_exactly(state).await;
    every_state_round_trips(state).await;
    detail_fields_read_back(state).await;
    a_shortfall_reads_back(state).await;
    a_retry_time_reads_back(state).await;
    checksums_read_back_in_order(state).await;
}

async fn records_read_back_exactly(state: &dyn StatePort) {
    let mut first = job(1, MAIN, "first.iso", "https://example.com/first.iso");
    first.directory = Some(std::env::temp_dir().join("bitwire contract"));
    let mut second = job(
        2,
        OTHER,
        "second.zip",
        "magnet:?xt=urn:btih:c9e15763f722f23e98a29decdfae341b98d53056",
    );
    second.total_bytes = None;
    second.completed_at = Some(Timestamp(1_800_000_000));
    second.position = -7;
    commit(
        state,
        vec![
            StateWrite::PutQueue(queue(MAIN, "Main")),
            StateWrite::PutQueue(queue(OTHER, "Other")),
            StateWrite::put_job(second.clone()),
            StateWrite::put_job(first.clone()),
        ],
    )
    .await;

    assert_eq!(
        state.job(first.id).await.expect("job"),
        Some(first.clone()),
        "job did not read back"
    );
    assert_eq!(
        state.jobs(None).await.expect("jobs"),
        vec![second.clone(), first.clone()],
        "jobs not in position order"
    );
    assert_eq!(
        state.jobs(Some(OTHER)).await.expect("jobs"),
        vec![second],
        "queue filter"
    );
    assert_eq!(state.queues().await.expect("queues").len(), 2);
    assert_eq!(state.job(JobId::from_parts(9, 9)).await.expect("job"), None);
}

async fn every_state_round_trips(state: &dyn StatePort) {
    let step = Some(StepIndex(2));
    let states = [
        State::Starting,
        State::Resolving,
        State::Active,
        State::Waiting,
        State::Verifying,
        State::PostProcessing { step: StepIndex(1) },
        State::Complete,
        State::Failed(Failure {
            kind: JobErrorKind::ChecksumMismatch,
            failed_step: None,
        }),
        State::Failed(Failure {
            kind: JobErrorKind::PostProcess,
            failed_step: step,
        }),
        State::Paused {
            reason: PauseReason::DiskFull,
            resume_step: None,
        },
        State::Paused {
            reason: PauseReason::InputRequired,
            resume_step: step,
        },
    ];
    for (n, expected) in (100..).zip(states) {
        let mut record = job(n, MAIN, "state", "https://example.com/state");
        record.state = expected;
        commit(state, vec![StateWrite::put_job(record.clone())]).await;
        let stored = state.job(record.id).await.expect("job").expect("stored job");
        assert_eq!(stored.state, expected, "state did not round-trip");
        commit(state, vec![StateWrite::DeleteJob(record.id)]).await;
    }
}

async fn detail_fields_read_back(state: &dyn StatePort) {
    let mut failed = job(30, MAIN, "failed.iso", "https://example.com/failed.iso");
    failed.state = State::Failed(Failure {
        kind: JobErrorKind::Network,
        failed_step: None,
    });
    failed.error_message = Some("request to example.com failed: reset".to_owned());
    failed.mime = Some("application/zip".to_owned());
    failed.has_ranges = Some(false);
    failed.started_at = Some(Timestamp(1_700_000_500));
    failed.elapsed_seconds = 75;
    failed.mismatch_restarts = 1;
    commit(state, vec![StateWrite::put_job(failed.clone())]).await;

    let stored = state.job(failed.id).await.expect("job");

    assert_eq!(stored, Some(failed.clone()), "detail fields did not read back");
    commit(state, vec![StateWrite::DeleteJob(failed.id)]).await;
}

async fn a_shortfall_reads_back(state: &dyn StatePort) {
    for needed_bytes in [Some(1 << 40), None] {
        let mut paused = job(31, MAIN, "paused.iso", "https://example.com/paused.iso");
        paused.state = State::Paused {
            reason: PauseReason::DiskFull,
            resume_step: None,
        };
        paused.disk_full = Some(DiskFull {
            volume: "Backup".to_owned(),
            needed_bytes,
        });
        commit(state, vec![StateWrite::put_job(paused.clone())]).await;

        let stored = state.job(paused.id).await.expect("job");

        assert_eq!(stored, Some(paused.clone()), "the shortfall did not read back");
        commit(state, vec![StateWrite::DeleteJob(paused.id)]).await;
    }
}

async fn a_retry_time_reads_back(state: &dyn StatePort) {
    let mut waiting = job(32, MAIN, "waiting.iso", "https://example.com/waiting.iso");
    waiting.state = State::Waiting;
    waiting.retry_at = Some(Timestamp(1_700_000_030));
    commit(state, vec![StateWrite::put_job(waiting.clone())]).await;

    let stored = state.job(waiting.id).await.expect("job");

    assert_eq!(stored, Some(waiting.clone()), "the retry time did not read back");
    commit(state, vec![StateWrite::DeleteJob(waiting.id)]).await;
}

async fn checksums_read_back_in_order(state: &dyn StatePort) {
    let mut mismatched = Checksum::from_text(&"ab".repeat(32), ChecksumOrigin::User).expect("SHA-256");
    mismatched.actual = Some(Digest::from_bytes(vec![0xcd; 32]));
    let mut verified =
        Checksum::from_text("blake3:00ff", ChecksumOrigin::Sidecar).unwrap_or_else(|_| Checksum {
            algorithm: Algorithm::from_name("xxh3"),
            expected: Digest::from_bytes(vec![0, 0xff]),
            scope: ChecksumScope::Range(64..128),
            origin: ChecksumOrigin::Plugin,
            actual: None,
            verified_at: None,
        });
    verified.verified_at = Some(Timestamp(1_700_000_040));
    let mut checked = job(33, MAIN, "checked.iso", "https://example.com/checked.iso");
    checked.checksums = vec![mismatched, verified];
    commit(state, vec![StateWrite::put_job(checked.clone())]).await;

    assert_eq!(
        state.job(checked.id).await.expect("job").map(|job| job.checksums),
        Some(checked.checksums.clone()),
        "checksums did not read back"
    );
    checked.checksums.truncate(1);
    commit(state, vec![StateWrite::put_job(checked.clone())]).await;
    let listed = state.jobs(Some(MAIN)).await.expect("jobs");
    let stored = listed
        .iter()
        .find(|job| job.id == checked.id)
        .map(|job| &job.checksums);
    assert_eq!(
        stored,
        Some(&checked.checksums),
        "a rewritten job kept old checksums"
    );
    commit(state, vec![StateWrite::DeleteJob(checked.id)]).await;
}
