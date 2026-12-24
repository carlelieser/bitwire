//! The file work a removal owes (ARCHITECTURE §9.2): it is stored with
//! the deletion of its job, cleared once done, and finished by the next
//! start when a crash or a stop cut it short, at most `MAX_STARTUP_WORK`
//! rows a start.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use crate::support::{Fixture, GatedProtocol, Setup, folder, idle};
use bw_app::{AddJob, Data, OwedAtStart, Removal};
use bw_core::ids::JobId;
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::path::{NameFolding, TargetPath};
use bw_core::ports::{
    FileWork, MAX_STARTUP_WORK, Preallocate, RemovalWork, StatePort, StateWrite, StoragePort,
};
use bw_testkit::fakes::MemoryStorage;

const TRASH: Removal = Removal {
    data: Data::Delete,
    expect: None,
};

/// A second engine on the first one's store and disk, as after a crash.
async fn start_again(fixture: &Fixture) -> Fixture {
    let setup = Setup {
        state: Arc::clone(&fixture.state),
        storage: Arc::clone(&fixture.storage),
        ..Setup::default()
    };
    Fixture::start_with(setup, GatedProtocol::open()).await
}

/// A finished job, and where its file is.
async fn finished(fixture: &Fixture, name: &str) -> (JobId, PathBuf) {
    let add = AddJob {
        input: Locator::parse(&format!("https://example.com/{name}.bin")).expect("URL"),
        directory: None,
        queue: None,
    };
    let id = fixture.engine.add(add).await.expect("add").id;
    let done = fixture.wait_for_state(id, State::Complete).await;
    (id, folder().join(done.name))
}

async fn owed(fixture: &Fixture) -> Vec<JobId> {
    let rows = fixture.state.removal_work(MAX_STARTUP_WORK).await.expect("read");
    rows.into_iter().map(|row| row.job).collect()
}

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

#[tokio::test(start_paused = true)]
async fn a_start_deletes_an_owed_part_and_leaves_any_name_a_listed_job_has() {
    let folding = NameFolding {
        is_case_insensitive: true,
        is_normalization_insensitive: false,
    };
    let setup = Setup {
        storage: Arc::new(MemoryStorage::default().with_name_folding(folding)),
        ..Setup::default()
    };
    let fixture = Fixture::start_with(setup, GatedProtocol::open()).await;
    let (listed, kept) = finished(&fixture, "kept").await;
    let shouted = kept.with_file_name(kept.file_name().expect("a name").to_string_lossy().to_uppercase());
    let target = TargetPath::new(folder().join("gone.bin")).expect("path");
    fixture
        .storage
        .prepare(&target, None, Preallocate::Auto)
        .await
        .expect("part");
    let gone = RemovalWork {
        job: JobId::from_parts(1, 1),
        work: FileWork::Discard(target.as_path().to_path_buf()),
    };
    // A row that outlived its work, for a job back on the list, and one on
    // a name a later job took.
    let back = RemovalWork {
        job: listed,
        work: FileWork::Trash(kept.clone()),
    };
    let taken = RemovalWork {
        job: JobId::from_parts(2, 2),
        work: FileWork::Trash(shouted),
    };
    let rows = [gone, back, taken].map(StateWrite::PutRemovalWork).to_vec();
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
        left: 2,
        has_more: false,
    };
    assert_eq!(again.engine.owed_at_start(), counted);
    assert_eq!(owed(&again).await, Vec::<JobId>::new());
}

#[tokio::test(start_paused = true)]
async fn a_start_works_through_a_bounded_number_of_rows_and_clears_the_rest() {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    let count = u64::try_from(MAX_STARTUP_WORK).expect("small") + 5;
    let rows = (1..=count).map(|n| {
        StateWrite::PutRemovalWork(RemovalWork {
            job: JobId::from_parts(n, u128::from(n)),
            work: FileWork::Trash(folder().join(format!("none-{n}.bin"))),
        })
    });
    fixture.state.commit(rows.collect()).await.expect("seed");
    let file = folder().join(format!("none-{count}.bin"));
    fixture.storage.put_file(&file, b"left");

    let again = start_again(&fixture).await;

    let counted = OwedAtStart {
        done: MAX_STARTUP_WORK,
        left: 0,
        has_more: true,
    };
    assert_eq!(again.engine.owed_at_start(), counted);
    assert_eq!(owed(&again).await, Vec::<JobId>::new(), "the rest are cleared");
    assert!(
        fixture.storage.file(&file).is_some(),
        "a row past the bound is never worked"
    );
}
