//! What each `storage.conflict` policy, or a job's own, does when a file
//! has the job's name (FEATURES F-4.2). Files appear through the fake
//! storage while the gate holds the transfer, so no order is left to chance.

use crate::support::{BLOCK, Fixture, GatedProtocol, Setup, URL, body, folder, settings};
use bw_app::{AddJob, NewJob, Settings};
use bw_core::api::settings::SettingsPatch;
use bw_core::job::{Failure, JobErrorKind, State};
use bw_core::locator::Locator;
use bw_core::path::{ConflictPolicy, TargetPath};
use bw_core::ports::{JobRecord, StoragePort};

const THEIRS: &[u8] = b"someone else's file";

fn download() -> AddJob {
    AddJob {
        input: Locator::parse(URL).expect("URL"),
        directory: None,
        queue: None,
    }
}

async fn under(conflict: ConflictPolicy, protocol: GatedProtocol) -> Fixture {
    let setup = Setup {
        settings: Settings {
            conflict,
            ..settings()
        },
        ..Setup::default()
    };
    Fixture::start_with(setup, protocol).await
}

fn put_theirs(fixture: &Fixture) {
    fixture.storage.put_file(folder().join("file.bin"), THEIRS);
}

fn file(fixture: &Fixture, name: &str) -> Option<Vec<u8>> {
    fixture.storage.file(&folder().join(name))
}

async fn settled(fixture: &Fixture, job: &JobRecord) -> JobRecord {
    fixture.wait_for(job.id, |job| job.state.is_terminal()).await
}

fn file_exists() -> State {
    State::Failed(Failure {
        kind: JobErrorKind::FileExists,
        failed_step: None,
    })
}

#[tokio::test(start_paused = true)]
async fn overwrite_keeps_the_name_and_replaces_the_file() {
    let fixture = under(ConflictPolicy::Overwrite, GatedProtocol::open()).await;
    put_theirs(&fixture);

    let job = fixture.engine.add(download()).await.expect("add");
    let done = settled(&fixture, &job).await;

    assert_eq!((job.name.as_str(), done.state), ("file.bin", State::Complete));
    assert_eq!(file(&fixture, "file.bin").as_deref(), Some(&body()[..]));
    assert_eq!(file(&fixture, "file (1).bin"), None);
}

#[tokio::test(start_paused = true)]
async fn overwrite_still_numbers_a_name_another_job_holds() {
    let fixture = under(ConflictPolicy::Overwrite, GatedProtocol::gated_at(BLOCK)).await;
    fixture.engine.add(download()).await.expect("add");

    let second = fixture.engine.add(download()).await.expect("add");

    assert_eq!(second.name, "file (1).bin");
}

#[tokio::test(start_paused = true)]
async fn skip_fails_before_fetching_and_leaves_the_file() {
    let fixture = under(ConflictPolicy::Skip, GatedProtocol::open()).await;
    put_theirs(&fixture);

    let job = fixture.engine.add(download()).await.expect("add");
    let done = settled(&fixture, &job).await;

    assert_eq!((job.name.as_str(), done.state), ("file.bin", file_exists()));
    assert!(
        fixture.protocol.opens().is_empty(),
        "{:?}",
        fixture.protocol.opens()
    );
    assert_eq!(file(&fixture, "file.bin").as_deref(), Some(THEIRS));
}

#[tokio::test(start_paused = true)]
async fn fail_keeps_a_download_a_file_meets_at_finalize_and_a_retry_places_it_once_the_name_is_free() {
    let fixture = under(ConflictPolicy::Fail, GatedProtocol::gated_at(2 * BLOCK)).await;
    let job = fixture.engine.add(download()).await.expect("add");
    fixture.wait_for(job.id, |job| job.completed_bytes >= BLOCK).await;
    put_theirs(&fixture);
    fixture.protocol.release();
    let failed = settled(&fixture, &job).await;
    assert_eq!(failed.state, file_exists());
    assert_eq!(file(&fixture, "file.bin").as_deref(), Some(THEIRS));
    let fetched = fixture.protocol.opens();
    let theirs = TargetPath::new(folder().join("file.bin")).expect("absolute");
    StoragePort::trash(&*fixture.storage, &theirs)
        .await
        .expect("trash");

    fixture.engine.retry(job.id, false).await.expect("retry");

    let done = fixture.wait_for_state(job.id, State::Complete).await;
    assert_eq!(done.name, "file.bin");
    assert_eq!(file(&fixture, "file.bin").as_deref(), Some(&body()[..]));
    assert_eq!(fixture.protocol.opens(), fetched, "the bytes were fetched again");
}

#[tokio::test(start_paused = true)]
async fn a_file_that_takes_the_name_during_the_download_is_replaced_under_overwrite() {
    let fixture = under(ConflictPolicy::Overwrite, GatedProtocol::gated_at(2 * BLOCK)).await;
    let job = fixture.engine.add(download()).await.expect("add");
    fixture.wait_for(job.id, |job| job.completed_bytes >= BLOCK).await;
    put_theirs(&fixture);

    fixture.protocol.release();

    let done = fixture.wait_for_state(job.id, State::Complete).await;
    assert_eq!(done.name, "file.bin");
    assert_eq!(file(&fixture, "file.bin").as_deref(), Some(&body()[..]));
}

#[tokio::test(start_paused = true)]
async fn a_jobs_own_policy_outranks_the_setting() {
    let fixture = under(ConflictPolicy::Rename, GatedProtocol::open()).await;
    put_theirs(&fixture);
    let new = NewJob {
        conflict: Some(ConflictPolicy::Overwrite),
        ..download().into()
    };

    let job = fixture.engine.add(new).await.expect("add");
    let done = settled(&fixture, &job).await;

    assert_eq!((done.name.as_str(), done.state), ("file.bin", State::Complete));
    assert_eq!(done.conflict.policy, ConflictPolicy::Overwrite);
    assert_eq!(file(&fixture, "file.bin").as_deref(), Some(&body()[..]));
}

#[tokio::test(start_paused = true)]
async fn a_patched_setting_applies_to_jobs_without_their_own() {
    let fixture = under(ConflictPolicy::Rename, GatedProtocol::open()).await;
    put_theirs(&fixture);
    let change = SettingsPatch {
        conflict: Some(ConflictPolicy::Skip),
        ..SettingsPatch::default()
    };
    let view = fixture.engine.patch_settings(&change).await.expect("patch");
    assert_eq!(view.storage.conflict, ConflictPolicy::Skip);

    let job = fixture.engine.add(download()).await.expect("add");
    let done = settled(&fixture, &job).await;

    assert_eq!((job.name.as_str(), done.state), ("file.bin", file_exists()));
}

#[tokio::test(start_paused = true)]
async fn a_job_keeps_the_policy_it_was_added_under_when_the_setting_changes() {
    let fixture = under(ConflictPolicy::Rename, GatedProtocol::gated_at(2 * BLOCK)).await;
    let job = fixture.engine.add(download()).await.expect("add");
    fixture.wait_for(job.id, |job| job.completed_bytes >= BLOCK).await;
    let change = SettingsPatch {
        conflict: Some(ConflictPolicy::Fail),
        ..SettingsPatch::default()
    };
    fixture.engine.patch_settings(&change).await.expect("patch");
    put_theirs(&fixture);

    fixture.protocol.release();

    let done = fixture.wait_for_state(job.id, State::Complete).await;
    assert_eq!(done.name, "file (1).bin");
    assert_eq!(done.conflict.policy, ConflictPolicy::Rename);
    assert_eq!(file(&fixture, "file.bin").as_deref(), Some(THEIRS));
}

#[tokio::test(start_paused = true)]
async fn a_numbered_name_skips_a_file_under_every_policy() {
    for policy in [
        ConflictPolicy::Overwrite,
        ConflictPolicy::Skip,
        ConflictPolicy::Fail,
    ] {
        let fixture = under(policy, GatedProtocol::gated_at(BLOCK)).await;
        fixture.storage.put_file(folder().join("file (1).bin"), THEIRS);
        fixture.engine.add(download()).await.expect("add");

        let second = fixture.engine.add(download()).await.expect("add");

        assert_eq!(second.name, "file (2).bin", "under {policy:?}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_kept_download_of_unknown_size_is_placed_by_a_retry_without_fetching_it_again() {
    let protocol = GatedProtocol::gated_at(BLOCK).without_size();
    let fixture = under(ConflictPolicy::Fail, protocol).await;
    let job = fixture.engine.add(download()).await.expect("add");
    fixture.wait_for(job.id, |job| job.completed_bytes >= BLOCK).await;
    put_theirs(&fixture);
    fixture.protocol.release();
    assert_eq!(settled(&fixture, &job).await.state, file_exists());
    let fetched = fixture.protocol.opens();
    let theirs = TargetPath::new(folder().join("file.bin")).expect("absolute");
    StoragePort::trash(&*fixture.storage, &theirs)
        .await
        .expect("trash");

    fixture.engine.retry(job.id, false).await.expect("retry");

    let done = fixture.wait_for_state(job.id, State::Complete).await;
    assert_eq!(done.name, "file.bin");
    assert_eq!(file(&fixture, "file.bin").as_deref(), Some(&body()[..]));
    assert_eq!(fixture.protocol.opens(), fetched, "the bytes were fetched again");
}
