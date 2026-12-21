mod support;

use std::ops::Range;

use bw_app::AddJob;
use bw_core::api::settings::{RemoteChange, SettingsPatch};
use bw_core::ids::JobId;
use bw_core::job::{Failure, JobErrorKind, State};
use bw_core::locator::Locator;
use bw_core::validator::Validator;
use support::{BLOCK, Fixture, GatedProtocol, URL, body, folder};

fn add() -> AddJob {
    AddJob {
        input: Locator::parse(URL).expect("fixture URL"),
        directory: None,
        queue: None,
    }
}

/// The validator a server serves after its file changed.
fn changed() -> Validator {
    Validator::StrongEtag("\"v2\"".to_owned())
}

fn setting(choice: RemoteChange) -> SettingsPatch {
    SettingsPatch {
        on_remote_change: Some(choice),
        ..SettingsPatch::default()
    }
}

/// A job with two of its four blocks written and checkpointed, held at the
/// gate. Its stored file carries the default validator.
async fn halfway() -> (Fixture, JobId) {
    let fixture = Fixture::start(GatedProtocol::gated_at(2 * BLOCK)).await;
    let job = fixture.engine.add(add()).await.expect("add");
    fixture
        .wait_for(job.id, |job| job.completed_bytes == 2 * BLOCK)
        .await;
    (fixture, job.id)
}

/// The first range each attempt opened. An attempt may open more to race
/// its last bytes (ARCHITECTURE §7.2), so only the first two are compared.
fn first_two_opens(fixture: &Fixture) -> Vec<Range<u64>> {
    fixture.protocol.opens().into_iter().take(2).collect()
}

/// Pauses a job, changes the source's file, and lets it run again.
async fn resume_after_change(fixture: &Fixture, id: JobId) {
    fixture.engine.pause(id).await.expect("pause");
    fixture.protocol.changed_to(changed());
    fixture.protocol.release();
    fixture.engine.resume(id).await.expect("resume");
}

#[tokio::test(start_paused = true)]
async fn a_changed_remote_restarts_the_job_by_default() {
    let (fixture, id) = halfway().await;

    resume_after_change(&fixture, id).await;
    fixture.wait_for_state(id, State::Complete).await;

    assert_eq!(
        first_two_opens(&fixture),
        vec![0..4 * BLOCK, 0..4 * BLOCK],
        "the second attempt should fetch from zero"
    );
    assert_eq!(
        fixture.storage.file(&folder().join("file.bin")).as_deref(),
        Some(&body()[..])
    );
}

#[tokio::test(start_paused = true)]
async fn a_changed_remote_fails_the_job_when_the_setting_says_fail() {
    let (fixture, id) = halfway().await;
    fixture
        .engine
        .patch_settings(&setting(RemoteChange::Fail))
        .await
        .expect("patch");

    resume_after_change(&fixture, id).await;
    let failed = fixture.wait_for(id, |job| job.state.is_terminal()).await;

    assert_eq!(
        failed.state,
        State::Failed(Failure {
            kind: JobErrorKind::RemoteChanged,
            failed_step: None,
        })
    );
    assert_eq!(
        fixture.protocol.opens(),
        vec![0..4 * BLOCK],
        "the failed attempt should open no range"
    );
}

#[tokio::test(start_paused = true)]
async fn a_changed_remote_keeps_progress_when_the_setting_says_trust() {
    let (fixture, id) = halfway().await;
    fixture
        .engine
        .patch_settings(&setting(RemoteChange::Trust))
        .await
        .expect("patch");

    resume_after_change(&fixture, id).await;
    fixture.wait_for_state(id, State::Complete).await;

    assert_eq!(
        first_two_opens(&fixture),
        vec![0..4 * BLOCK, 2 * BLOCK..4 * BLOCK],
        "the second attempt should fetch only the missing blocks"
    );
    assert_eq!(
        fixture.storage.file(&folder().join("file.bin")).as_deref(),
        Some(&body()[..])
    );
}

#[tokio::test(start_paused = true)]
async fn a_redownload_fetches_the_whole_file_after_a_change_failure() {
    let (fixture, id) = halfway().await;
    fixture
        .engine
        .patch_settings(&setting(RemoteChange::Fail))
        .await
        .expect("patch");

    resume_after_change(&fixture, id).await;
    fixture.wait_for(id, |job| job.state.is_terminal()).await;
    fixture.engine.retry(id, true).await.expect("retry");
    fixture.wait_for_state(id, State::Complete).await;

    assert_eq!(
        first_two_opens(&fixture),
        vec![0..4 * BLOCK, 0..4 * BLOCK],
        "the retry should fetch from zero, not fail again"
    );
    assert_eq!(
        fixture.storage.file(&folder().join("file.bin")).as_deref(),
        Some(&body()[..])
    );
}
