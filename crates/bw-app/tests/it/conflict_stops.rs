//! Where `skip` and `fail` stop a job whose name a file has, and what they
//! say stopped it (FEATURES F-4.2). The gate holds each transfer, and files
//! appear through the fake storage, so no order is left to chance.

use crate::support::{BLOCK, Fixture, GatedProtocol, Setup, URL, body, folder, settings};
use bw_app::{AddJob, AppError, NewJob, Settings};
use bw_core::api::add::OnDuplicate;
use bw_core::job::{Failure, JobErrorKind, State};
use bw_core::locator::Locator;
use bw_core::path::{ConflictPolicy, TargetPath};
use bw_core::ports::{FailureDetail, JobRecord, StoragePort};

const THEIRS: &[u8] = b"someone else's file";

fn download(name: Option<&str>) -> NewJob {
    download_of(URL, name)
}

fn download_of(url: &str, name: Option<&str>) -> NewJob {
    let add = AddJob {
        input: Locator::parse(url).expect("URL"),
        directory: None,
        queue: None,
    };
    NewJob {
        name: name.map(str::to_owned),
        ..add.into()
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
    let fixture = Fixture::start_with(setup, protocol).await;
    fixture.storage.put_file(folder().join("file.bin"), THEIRS);
    fixture
}

fn theirs_kept(fixture: &Fixture) -> bool {
    fixture.storage.file(&folder().join("file.bin")).as_deref() == Some(THEIRS)
}

/// The job once it failed, with the policy that stopped it.
async fn stopped(fixture: &Fixture, job: &JobRecord) -> (State, Option<FailureDetail>) {
    let done = fixture.wait_for(job.id, |job| job.state.is_terminal()).await;
    (done.state, done.failure_detail())
}

fn file_exists(detail: FailureDetail) -> (State, Option<FailureDetail>) {
    let failure = Failure {
        kind: JobErrorKind::FileExists,
        failed_step: None,
    };
    (State::Failed(failure), Some(detail))
}

#[tokio::test(start_paused = true)]
async fn skip_with_a_chosen_name_a_file_has_adds_no_job() {
    let fixture = under(ConflictPolicy::Skip, GatedProtocol::open()).await;
    let other = format!("{URL}?row=1");
    let adds = vec![download(Some("other.bin")), download_of(&other, Some("file.bin"))];

    let added = fixture.engine.add_all(adds, OnDuplicate::Add).await.expect("add");
    let alone = fixture.engine.add(download(Some("file.bin"))).await;

    assert_eq!(added.not_added, [1]);
    assert_eq!(added.jobs.len(), 1);
    assert!(matches!(alone, Err(AppError::NameTaken(name)) if name == "file.bin"));
    assert_eq!(fixture.engine.jobs().await.expect("jobs").len(), 1);
    assert!(theirs_kept(&fixture));
}

#[tokio::test(start_paused = true)]
async fn fail_stops_before_fetching_when_the_file_is_known_first() {
    for name in [Some("file.bin"), None] {
        let fixture = under(ConflictPolicy::Fail, GatedProtocol::open()).await;

        let job = fixture.engine.add(download(name)).await.expect("add");

        let stop = stopped(&fixture, &job).await;
        assert_eq!(stop, file_exists(FailureDetail::ConflictFail), "named {name:?}");
        assert!(fixture.protocol.opens().is_empty(), "named {name:?}");
        assert!(theirs_kept(&fixture));
    }
}

#[tokio::test(start_paused = true)]
async fn skip_says_it_stopped_the_job_found_after_the_probe() {
    let fixture = under(ConflictPolicy::Skip, GatedProtocol::open()).await;

    let job = fixture.engine.add(download(None)).await.expect("add");

    let stop = stopped(&fixture, &job).await;
    assert_eq!(stop, file_exists(FailureDetail::ConflictSkip));
    assert!(fixture.protocol.opens().is_empty());
}

#[tokio::test(start_paused = true)]
async fn skip_stops_fetching_once_a_file_takes_the_name_mid_download() {
    let fixture = under(ConflictPolicy::Skip, GatedProtocol::gated_at(2 * BLOCK)).await;
    let theirs = TargetPath::new(folder().join("file.bin")).expect("absolute");
    StoragePort::trash(&*fixture.storage, &theirs)
        .await
        .expect("trash");
    let job = fixture.engine.add(download(None)).await.expect("add");
    fixture.wait_for(job.id, |job| job.completed_bytes >= BLOCK).await;
    fixture.storage.put_file(folder().join("file.bin"), THEIRS);

    let stop = stopped(&fixture, &job).await;

    assert_eq!(stop, file_exists(FailureDetail::ConflictSkip));
    let failed = fixture.engine.job(job.id).await.expect("job");
    assert!(failed.completed_bytes <= 2 * BLOCK, "{}", failed.completed_bytes);
    assert_eq!(fixture.protocol.live(URL), 0, "a stream is still open");
    assert!(theirs_kept(&fixture));
}

#[tokio::test(start_paused = true)]
async fn a_retry_checks_the_name_again() {
    let fixture = under(ConflictPolicy::Fail, GatedProtocol::open()).await;
    let job = fixture.engine.add(download(None)).await.expect("add");
    stopped(&fixture, &job).await;

    fixture.engine.retry(job.id, false).await.expect("retry");
    let again = stopped(&fixture, &job).await;
    assert_eq!(again, file_exists(FailureDetail::ConflictFail));
    assert!(fixture.protocol.opens().is_empty());
    let theirs = TargetPath::new(folder().join("file.bin")).expect("absolute");
    StoragePort::trash(&*fixture.storage, &theirs)
        .await
        .expect("trash");

    fixture.engine.retry(job.id, false).await.expect("retry");

    let done = fixture.wait_for_state(job.id, State::Complete).await;
    assert_eq!(done.name, "file.bin");
    assert_eq!(
        fixture.storage.file(&folder().join("file.bin")).as_deref(),
        Some(&body()[..])
    );
}
