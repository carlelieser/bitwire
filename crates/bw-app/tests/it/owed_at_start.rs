//! What a start reports of the file work removals owed (ARCHITECTURE
//! §9.2): work the disk refuses stays owed and is named in one warning,
//! and a volume that will not say how it compares names is compared as
//! the strictest one, so a name a listed job may have is left alone. A
//! row the store would not clear goes with the next commit that can.

use std::path::PathBuf;
use std::sync::Arc;

use crate::support::faulty_state::FaultyState;
use crate::support::owed::{finished, owe_trash, owed, start_again};
use crate::support::{Fixture, GatedProtocol, Setup, folder};
use bw_app::{Data, OwedAtStart, Removal};
use bw_core::ids::JobId;
use bw_testkit::fakes::MemoryState;

const TRASH: Removal = Removal {
    data: Data::Delete,
    expect: None,
};

#[tokio::test(start_paused = true)]
async fn a_row_the_disk_refuses_is_left_owed_and_named_in_the_warning() {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    let file = folder().join("stuck.bin");
    fixture.storage.put_file(&file, b"stuck");
    owe_trash(&fixture, 1, file.clone()).await;
    fixture.storage.fail_next("trash");

    let again = start_again(&fixture).await;

    let counted = OwedAtStart {
        left: 1,
        ..OwedAtStart::default()
    };
    assert_eq!(again.engine.owed_at_start(), counted);
    assert_eq!(owed(&again).await, [JobId::from_parts(1, 1)], "the row is kept");
    assert!(fixture.storage.file(&file).is_some(), "the file stays");
    let warning = again.engine.owed_at_start().warning().expect("a warning");
    assert_eq!(
        warning,
        "removal work at start: 0 done, 1 left (the disk refused it), 0 skipped \
         (another job now has the path), 0 could not be named; their data is kept; \
         what is left runs again at the next start"
    );
}

#[tokio::test(start_paused = true)]
async fn a_row_whose_path_no_job_can_have_warns_once_and_goes_with_its_data_untouched() {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    let nameless = PathBuf::from("relative/stuck.bin");
    fixture.storage.put_file(&nameless, b"stuck");
    owe_trash(&fixture, 1, nameless.clone()).await;

    let again = start_again(&fixture).await;

    let counted = OwedAtStart {
        invalid: 1,
        ..OwedAtStart::default()
    };
    assert_eq!(again.engine.owed_at_start(), counted);
    let warning = again.engine.owed_at_start().warning().expect("a warning");
    assert_eq!(
        warning,
        "removal work at start: 0 done, 0 left (the disk refused it), 0 skipped \
         (another job now has the path), 1 could not be named; their data is kept; \
         what is left runs again at the next start"
    );
    assert_eq!(owed(&again).await, Vec::<JobId>::new(), "the row goes");
    let ops = fixture.storage.ops();
    assert!(
        ops.iter().all(|op| op.path != nameless),
        "nothing touched it: {ops:?}"
    );
    assert!(fixture.storage.file(&nameless).is_some(), "its data stays");

    let third = start_again(&again).await;

    assert_eq!(third.engine.owed_at_start(), OwedAtStart::default());
    assert_eq!(third.engine.owed_at_start().warning(), None, "it warns once");
}

#[tokio::test(start_paused = true)]
async fn a_volume_that_will_not_say_how_it_compares_names_leaves_a_name_differing_only_in_case() {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    let (_, kept) = finished(&fixture, "kept").await;
    let name = kept.file_name().expect("a name").to_string_lossy().to_uppercase();
    let shouted = kept.with_file_name(name);
    fixture.storage.put_file(&shouted, b"another");
    owe_trash(&fixture, 1, shouted.clone()).await;
    fixture.storage.fail_next("name_folding");

    let again = start_again(&fixture).await;

    assert!(fixture.storage.file(&shouted).is_some(), "the file is untouched");
    assert!(
        fixture.storage.file(&kept).is_some(),
        "the listed job keeps its file"
    );
    let counted = OwedAtStart {
        skipped: 1,
        ..OwedAtStart::default()
    };
    assert_eq!(again.engine.owed_at_start(), counted);
    assert_eq!(owed(&again).await, Vec::<JobId>::new(), "a skipped row goes");
}

#[tokio::test(start_paused = true)]
async fn a_restore_takes_away_the_row_a_refused_clear_left() {
    let memory = Arc::new(MemoryState::default());
    let port = Arc::new(FaultyState::refusing_a_clear(Arc::clone(&memory)));
    let setup = Setup {
        state: memory,
        ..Setup::default()
    };
    let fixture = Fixture::start_over(setup, GatedProtocol::open(), port.clone()).await;
    let (id, file) = finished(&fixture, "one").await;

    let removed = fixture.engine.remove_jobs(&[id], TRASH).await.expect("remove");
    assert!(port.has_refused(), "the batch's clear was refused");
    assert_eq!(owed(&fixture).await, [id], "the row outlived its work");
    let undo = removed.undo.expect("an undo");
    fixture.engine.restore(undo).await.expect("restore");

    assert_eq!(owed(&fixture).await, Vec::<JobId>::new());
    assert!(fixture.storage.file(&file).is_some(), "the file is back");
}

#[tokio::test(start_paused = true)]
async fn the_next_removal_takes_away_the_row_a_refused_clear_left() {
    let memory = Arc::new(MemoryState::default());
    let port = Arc::new(FaultyState::refusing_a_clear(Arc::clone(&memory)));
    let setup = Setup {
        state: memory,
        ..Setup::default()
    };
    let fixture = Fixture::start_over(setup, GatedProtocol::open(), port.clone()).await;
    let (one, _) = finished(&fixture, "one").await;
    let (two, _) = finished(&fixture, "two").await;

    fixture.engine.remove_jobs(&[one], TRASH).await.expect("remove");
    assert_eq!(owed(&fixture).await, [one], "the row outlived its work");
    fixture.engine.remove_jobs(&[two], TRASH).await.expect("remove");

    assert_eq!(owed(&fixture).await, Vec::<JobId>::new());
}
