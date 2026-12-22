//! What becomes of a part `fail` keeps when a file takes the job's name
//! mid-download (ARCHITECTURE §7.5). The gate holds the transfer while the
//! file appears, so no order is left to chance.

mod support;

use bw_app::{AddJob, Data, NewJob, Settings};
use bw_core::checksum::{Checksum, ChecksumOrigin, ChecksumScope};
use bw_core::job::{Failure, JobErrorKind, State};
use bw_core::locator::Locator;
use bw_core::path::{ConflictPolicy, TargetPath};
use bw_core::ports::{JobRecord, Preallocate, StoragePort, VerifyPort};
use bw_testkit::fakes::{FNV1A_64, FnvVerifier};
use bytes::Bytes;
use support::{BLOCK, Fixture, GatedProtocol, Setup, URL, body, folder, settings};

const THEIRS: &[u8] = b"someone else's file";

fn target() -> TargetPath {
    TargetPath::new(folder().join("file.bin")).expect("absolute")
}

/// The whole file's digest, as the user gives it.
async fn given_checksum() -> Checksum {
    let mut hasher = FnvVerifier::default().hasher(&FNV1A_64).await.expect("fnv");
    hasher.update(&body());
    Checksum {
        algorithm: FNV1A_64.clone(),
        expected: hasher.finish(),
        scope: ChecksumScope::WholeFile,
        resource: None,
        origin: ChecksumOrigin::User,
        actual: None,
        verified_at: None,
    }
}

/// A job under `fail` whose part was kept because a file took its name
/// mid-download, with that file still there.
async fn kept(checksums: Vec<Checksum>) -> (Fixture, JobRecord) {
    let setup = Setup {
        settings: Settings {
            conflict: ConflictPolicy::Fail,
            ..settings()
        },
        ..Setup::default()
    };
    let fixture = Fixture::start_with(setup, GatedProtocol::gated_at(2 * BLOCK)).await;
    let add = AddJob {
        input: Locator::parse(URL).expect("URL"),
        directory: None,
        queue: None,
    };
    let new = NewJob {
        checksums,
        ..add.into()
    };
    let job = fixture.engine.add(new).await.expect("add");
    fixture.wait_for(job.id, |job| job.completed_bytes >= BLOCK).await;
    fixture.storage.put_file(target().as_path(), THEIRS);
    fixture.protocol.release();
    let failure = Failure {
        kind: JobErrorKind::FileExists,
        failed_step: None,
    };
    let failed = fixture.wait_for(job.id, |job| job.state.is_terminal()).await;
    assert_eq!(failed.state, State::Failed(failure));
    (fixture, job)
}

#[tokio::test(start_paused = true)]
async fn removing_a_job_with_its_data_leaves_the_file_that_stopped_it() {
    let (fixture, job) = kept(Vec::new()).await;

    fixture.engine.remove(job.id, Data::Delete).await.expect("remove");

    assert_eq!(fixture.storage.file(target().as_path()).as_deref(), Some(THEIRS));
    assert_eq!(fixture.storage.trashed(target().as_path()), None);
}

#[tokio::test(start_paused = true)]
async fn a_kept_part_changed_on_disk_is_verified_again_before_it_is_placed() {
    let (fixture, job) = kept(vec![given_checksum().await]).await;
    let storage: &dyn StoragePort = &*fixture.storage;
    let part = storage
        .prepare(&target(), None, Preallocate::None)
        .await
        .expect("reopen");
    storage
        .write_at(&part, 0, Bytes::from_static(b"tampered"))
        .await
        .expect("tamper");
    storage.close(part).await.expect("close");
    storage.trash(&target()).await.expect("trash theirs");
    let fetched = fixture.protocol.opens().len();

    fixture.engine.retry(job.id, false).await.expect("retry");

    let done = fixture.wait_for_state(job.id, State::Complete).await;
    assert_eq!(
        fixture.storage.file(target().as_path()).as_deref(),
        Some(&body()[..])
    );
    assert!(
        fixture.protocol.opens().len() > fetched,
        "the changed part was placed"
    );
    assert!(done.checksums.iter().all(Checksum::is_verified));
}
