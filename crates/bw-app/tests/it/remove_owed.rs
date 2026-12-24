//! The file work a removal owes (ARCHITECTURE §9.2): it is stored with
//! the deletion of its job, cleared once done, and finished by the next
//! start when a crash or a stop cut it short, at most `MAX_STARTUP_WORK`
//! rows a start; the rest wait for the start after.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use crate::support::owed::{finished, owed, start_again};
use crate::support::{Fixture, GatedProtocol, Setup, folder, idle};
use bw_app::{Data, OwedAtStart, Removal};
use bw_core::ids::JobId;
use bw_core::path::{NameFolding, TargetPath};
use bw_core::ports::{
    FileWork, MAX_STARTUP_WORK, Preallocate, RemovalWork, StatePort, StateWrite, StoragePort,
};
use bw_testkit::fakes::MemoryStorage;

const TRASH: Removal = Removal {
    data: Data::Delete,
    expect: None,
};

#[tokio::test(start_paused = true)]
async fn a_batch_owes_nothing_once_its_files_moved() {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    let (id, _) = finished(&fixture, "one").await;

    fixture.storage.hold_next_trash();
    let engine = fixture.engine.clone();
    let removing = tokio::spawn(async move { engine.remove_jobs(&[id], TRASH).await });
    fixture.storage.trash_held().await;
    assert_eq!(owed(&fixture).await, [id], "owed from the commit on");
    fixture.storage.release_trash();
    removing.await.expect("task").expect("remove");

    assert_eq!(owed(&fixture).await, Vec::<JobId>::new());
}

#[tokio::test(start_paused = true)]
async fn a_start_finishes_the_file_work_a_crash_cut_short() {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    let (id, file) = finished(&fixture, "one").await;
    fixture.storage.hold_next_trash();
    let engine = fixture.engine.clone();
    drop(tokio::spawn(
        async move { engine.remove_jobs(&[id], TRASH).await },
    ));
    fixture.storage.trash_held().await;

    // The process ends here: its move never reaches the disk.
    let again = start_again(&fixture).await;

    assert_eq!(fixture.storage.file(&file), None, "no file is left with no job");
    assert!(fixture.storage.trashed(&file).is_some(), "it went to the Trash");
    let counted = OwedAtStart {
        done: 1,
        ..OwedAtStart::default()
    };
    assert_eq!(again.engine.owed_at_start(), counted);
    assert_eq!(
        again.engine.owed_at_start().warning(),
        None,
        "a start that finished says nothing"
    );
    assert_eq!(owed(&again).await, Vec::<JobId>::new());
}

#[tokio::test(start_paused = true)]
async fn a_start_finishes_the_file_work_a_stop_cut_short() {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    let (one, two) = (finished(&fixture, "one").await, finished(&fixture, "two").await);
    let ids = [one.0, two.0];
    fixture.storage.hold_next_trash();
    let engine = fixture.engine.clone();
    let removing = tokio::spawn(async move { engine.remove_jobs(&ids, TRASH).await });
    fixture.storage.trash_held().await;
    let engine = fixture.engine.clone();
    let stopping = tokio::spawn(async move { engine.stop().await });
    idle().await;
    tokio::time::advance(Duration::from_secs(3)).await;
    stopping.await.expect("stop");
    removing.await.expect("task").expect("remove");
    assert_eq!(owed(&fixture).await.len(), 2, "both moves stay owed");

    let again = start_again(&fixture).await;

    for file in [one.1, two.1] {
        assert_eq!(
            fixture.storage.file(&file),
            None,
            "{} is left with no job",
            file.display()
        );
        assert!(
            fixture.storage.trashed(&file).is_some(),
            "{} went to the Trash",
            file.display()
        );
    }
    assert_eq!(again.engine.owed_at_start().done, 2);
}

/// An engine on a volume that compares names ignoring case.
async fn case_insensitive() -> Fixture {
    let folding = NameFolding {
        is_case_insensitive: true,
        is_normalization_insensitive: false,
    };
    let setup = Setup {
        storage: Arc::new(MemoryStorage::default().with_name_folding(folding)),
        ..Setup::default()
    };
    Fixture::start_with(setup, GatedProtocol::open()).await
}

#[tokio::test(start_paused = true)]
async fn a_start_deletes_an_owed_part_and_leaves_any_name_a_listed_job_has() {
    let fixture = case_insensitive().await;
    let (listed, kept) = finished(&fixture, "kept").await;
    let shouted = kept.with_file_name(kept.file_name().expect("a name").to_string_lossy().to_uppercase());
    let target = TargetPath::new(folder().join("gone.bin")).expect("path");
    fixture
        .storage
        .prepare(&target, None, Preallocate::Auto)
        .await
        .expect("part");
    let gone = StateWrite::PutRemovalWork(RemovalWork {
        job: JobId::from_parts(1, 1),
        work: FileWork::Discard(target.as_path().to_path_buf()),
    });
    // A row that outlived its work, for a job back on the list, and one on
    // a name a later job took.
    let back = owing_trash(listed, kept.clone());
    let taken = owing(2, shouted);
    let rows = vec![gone, back, taken];
    fixture.state.commit(rows).await.expect("seed");

    let again = start_again(&fixture).await;

    assert_eq!(
        fixture.storage.parts(),
        Vec::<PathBuf>::new(),
        "the part is deleted"
    );
    assert!(
        fixture.storage.file(&kept).is_some(),
        "a listed job keeps its file"
    );
    let counted = OwedAtStart {
        done: 1,
        skipped: 2,
        ..OwedAtStart::default()
    };
    assert_eq!(again.engine.owed_at_start(), counted);
    assert_eq!(owed(&again).await, Vec::<JobId>::new());
}

#[tokio::test(start_paused = true)]
async fn a_start_works_through_a_bounded_number_of_rows_and_leaves_the_rest_for_the_next() {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    let count = u64::try_from(MAX_STARTUP_WORK).expect("small") + 1;
    let rows = (1..=count).map(|n| {
        StateWrite::PutRemovalWork(RemovalWork {
            job: JobId::from_parts(n, u128::from(n)),
            work: FileWork::Trash(folder().join(format!("none-{n}.bin"))),
        })
    });
    fixture.state.commit(rows.collect()).await.expect("seed");
    let last = JobId::from_parts(count, u128::from(count));
    let file = folder().join(format!("none-{count}.bin"));
    fixture.storage.put_file(&file, b"left");

    let again = start_again(&fixture).await;

    let counted = OwedAtStart {
        done: MAX_STARTUP_WORK,
        has_more: true,
        ..OwedAtStart::default()
    };
    assert_eq!(again.engine.owed_at_start(), counted);
    assert_eq!(owed(&again).await, [last], "the row past the bound waits");
    assert!(
        fixture.storage.file(&file).is_some(),
        "a row past the bound is not worked"
    );
    let warning = again.engine.owed_at_start().warning().expect("a warning");
    assert!(warning.contains("more past the 10,000-row bound"), "{warning}");

    let third = start_again(&again).await;

    assert_eq!(fixture.storage.file(&file), None, "the next start works it");
    assert_eq!(third.engine.owed_at_start().done, 1);
}

/// Owes moving `file` to the Trash for the job numbered `n`.
fn owing(n: u64, file: PathBuf) -> StateWrite {
    owing_trash(JobId::from_parts(n, u128::from(n)), file)
}

/// Owes moving `file` to the Trash for `job`.
fn owing_trash(job: JobId, file: PathBuf) -> StateWrite {
    StateWrite::PutRemovalWork(RemovalWork {
        job,
        work: FileWork::Trash(file),
    })
}

#[tokio::test(start_paused = true)]
async fn a_row_behind_a_bound_of_rows_the_disk_refuses_is_done_by_the_second_start() {
    let locked = folder().join("locked");
    let storage = MemoryStorage::default()
        .with_folder(folder())
        .with_read_only_folder(&locked);
    let setup = Setup {
        storage: Arc::new(storage),
        ..Setup::default()
    };
    let fixture = Fixture::start_with(setup, GatedProtocol::open()).await;
    let count = u64::try_from(MAX_STARTUP_WORK).expect("small");
    let refused = (1..=count).map(|n| owing(n, locked.join(format!("stuck-{n}.bin"))));
    let file = folder().join("good.bin");
    fixture.storage.put_file(&file, b"good");
    let rows = refused.chain([owing(count + 1, file.clone())]);
    fixture.state.commit(rows.collect()).await.expect("seed");

    let again = start_again(&fixture).await;

    assert_eq!(again.engine.owed_at_start().left, MAX_STARTUP_WORK);
    assert!(
        fixture.storage.file(&file).is_some(),
        "the good row waits past the bound"
    );

    let third = start_again(&again).await;

    assert_eq!(
        fixture.storage.file(&file),
        None,
        "the refused rows wait behind it"
    );
    assert_eq!(third.engine.owed_at_start().done, 1);
}
