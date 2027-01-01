use bw_core::bounded::{Label, Message};
use bw_core::category::FolderKept;
use bw_core::ids::JobId;
use bw_core::job::{Failure, JobErrorKind, PauseReason, State, StepIndex};
use bw_core::path::ConflictPolicy;
use bw_core::ports::{DiskFull, FailureDetail, RecordedFailure, StatePort, StateWrite};
use bw_core::time::Timestamp;

use super::state::{MAIN, OTHER, commit, job, queue};

/// Creates the queues the rest of the state suite uses.
pub async fn run(state: &dyn StatePort) {
    records_read_back_exactly(state).await;
    every_state_round_trips(state).await;
    detail_fields_read_back(state).await;
    a_shortfall_reads_back(state).await;
    a_retry_time_reads_back(state).await;
    a_conflict_policy_reads_back(state).await;
    a_kept_folder_reads_back(state).await;
}

async fn records_read_back_exactly(state: &dyn StatePort) {
    let mut first = job(1, MAIN, "first.iso", "https://example.com/first.iso");
    first.placement.directory = Some(std::env::temp_dir().join("bitwire contract"));
    let mut second = job(
        2,
        OTHER,
        "second.zip",
        "magnet:?xt=urn:btih:c9e15763f722f23e98a29decdfae341b98d53056",
    );
    second.content.total_bytes = None;
    second.status.completed_at = Some(Timestamp(1_800_000_000));
    second.scheduling.position = -7;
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
        record.status.state = expected;
        commit(state, vec![StateWrite::put_job(record.clone())]).await;
        let stored = state.job(record.id).await.expect("job").expect("stored job");
        assert_eq!(stored.status.state, expected, "state did not round-trip");
        commit(state, vec![StateWrite::DeleteJob(record.id)]).await;
    }
}

async fn detail_fields_read_back(state: &dyn StatePort) {
    let mut failed = job(30, MAIN, "failed.iso", "https://example.com/failed.iso");
    failed.status.state = State::Failed(Failure {
        kind: JobErrorKind::Network,
        failed_step: None,
    });
    failed.errors.failure = Some(RecordedFailure {
        detail: Some(FailureDetail::CredentialsUnavailable),
        ..RecordedFailure::said(Message::cut("request to example.com failed: reset"))
    });
    failed.content.mime = Some(Label::cut("application/zip"));
    failed.content.has_ranges = Some(false);
    failed.status.started_at = Some(Timestamp(1_700_000_500));
    failed.status.elapsed_seconds = 75;
    failed.content.mismatch_restarts = 1;
    failed.limits.max_connections = Some(32);
    failed.limits.download_limit = Some(100_000_000_000);
    failed.source.context_revision = 3;
    failed.content.ignores_content_digest = true;
    failed.content.has_seen_content_digest = true;
    failed.placement.category = "my-isos".to_owned();
    failed.placement.is_category_chosen = true;
    failed.placement.is_folder_by_category = true;
    commit(state, vec![StateWrite::put_job(failed.clone())]).await;

    let stored = state.job(failed.id).await.expect("job");

    assert_eq!(stored, Some(failed.clone()), "detail fields did not read back");
    commit(state, vec![StateWrite::DeleteJob(failed.id)]).await;
}

async fn a_shortfall_reads_back(state: &dyn StatePort) {
    let fulls = [
        DiskFull::on(Label::cut("Backup"), Some(1 << 40)),
        DiskFull::on(Label::cut("Backup"), None),
        DiskFull::data_folder(Some(Label::cut("Macintosh HD"))),
        DiskFull::data_folder(None),
    ];
    for full in fulls {
        let mut paused = job(31, MAIN, "paused.iso", "https://example.com/paused.iso");
        paused.status.state = State::Paused {
            reason: PauseReason::DiskFull,
            resume_step: None,
        };
        paused.errors.disk_full = Some(full);
        commit(state, vec![StateWrite::put_job(paused.clone())]).await;

        let stored = state.job(paused.id).await.expect("job");

        assert_eq!(stored, Some(paused.clone()), "the shortfall did not read back");
        commit(state, vec![StateWrite::DeleteJob(paused.id)]).await;
    }
}

async fn a_retry_time_reads_back(state: &dyn StatePort) {
    let mut waiting = job(32, MAIN, "waiting.iso", "https://example.com/waiting.iso");
    waiting.status.state = State::Waiting;
    waiting.scheduling.retry_at = Some(Timestamp(1_700_000_030));
    commit(state, vec![StateWrite::put_job(waiting.clone())]).await;

    let stored = state.job(waiting.id).await.expect("job");

    assert_eq!(stored, Some(waiting.clone()), "the retry time did not read back");
    commit(state, vec![StateWrite::DeleteJob(waiting.id)]).await;
}

async fn a_conflict_policy_reads_back(state: &dyn StatePort) {
    let policies = [
        ConflictPolicy::Rename,
        ConflictPolicy::Overwrite,
        ConflictPolicy::Skip,
        ConflictPolicy::Fail,
    ];
    for conflict in policies {
        let mut record = job(36, MAIN, "chosen.iso", "https://example.com/chosen.iso");
        record.placement.directory = Some(std::env::temp_dir().join("chosen"));
        record.placement.conflict = conflict.into();
        commit(state, vec![StateWrite::put_job(record.clone())]).await;

        let stored = state.job(record.id).await.expect("job");

        assert_eq!(
            stored,
            Some(record.clone()),
            "conflict {conflict:?} did not read back"
        );
        commit(state, vec![StateWrite::DeleteJob(record.id)]).await;
    }
}

async fn a_kept_folder_reads_back(state: &dyn StatePort) {
    let mut kept = job(37, MAIN, "kept.pdf", "https://example.com/kept.pdf");
    kept.placement.folder_kept = Some(FolderKept::too_long("documents"));
    commit(state, vec![StateWrite::put_job(kept.clone())]).await;

    let stored = state.job(kept.id).await.expect("job");

    assert_eq!(stored, Some(kept.clone()), "a kept folder did not read back");
    commit(state, vec![StateWrite::DeleteJob(kept.id)]).await;
}
