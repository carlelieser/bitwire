//! A start's replay of a torrent's journaled removal (ARCHITECTURE §9.2,
//! A-113): it does each row's action, never what the file's name says,
//! counts a file already gone as done, leaves one a listed job has now,
//! and keeps the row while a file the disk refused is pending.

use bw_app::OwedAtStart;
use bw_core::path::TargetPath;
use bw_core::ports::{FileAction, FileState, Preallocate, StoragePort};

use crate::support::journal::{file, files_of, finished, flat, owe, owed, start_again};
use crate::support::swarm::{SwarmFixture, part_of, placed};

#[tokio::test(start_paused = true)]
async fn a_file_already_gone_at_a_start_is_done() {
    let fixture = SwarmFixture::start().await;
    fixture.storage.put_file(placed("album/here.bin"), b"here");
    let gone = (placed("album/gone.bin"), FileAction::Trash);
    owe(
        &fixture,
        vec![gone, (placed("album/here.bin"), FileAction::Trash)],
    )
    .await;

    let again = start_again(&fixture).await;

    let done = OwedAtStart {
        done: 1,
        ..OwedAtStart::default()
    };
    assert_eq!(again.engine.owed_at_start(), done);
    assert_eq!(owed(&*again.state).await, Vec::new());
    assert_eq!(
        fixture.storage.trashed(&placed("album/here.bin")).as_deref(),
        Some(&b"here"[..])
    );
}

#[tokio::test(start_paused = true)]
async fn a_start_does_each_file_s_action_never_what_its_name_says() {
    let fixture = SwarmFixture::start().await;
    let target = TargetPath::new(placed("album/a.bin")).expect("absolute");
    let part = fixture.storage.prepare(&target, None, Preallocate::None).await;
    fixture
        .storage
        .close(part.expect("a part"))
        .await
        .expect("closed");
    let mine = placed("album/b.bwpart");
    fixture.storage.put_file(&mine, b"mine");
    owe(
        &fixture,
        vec![
            (target.part_path(), FileAction::Delete),
            (mine.clone(), FileAction::Trash),
        ],
    )
    .await;

    start_again(&fixture).await;

    assert_eq!(
        part_of(&fixture.storage, "album/a.bin").await,
        None,
        "the part is deleted"
    );
    assert_eq!(
        fixture.storage.trashed(&target.part_path()),
        None,
        "never trashed"
    );
    assert_eq!(fixture.storage.file(&mine), None);
    assert_eq!(
        fixture.storage.trashed(&mine).as_deref(),
        Some(&b"mine"[..]),
        "the file is trashed"
    );
}

#[tokio::test(start_paused = true)]
async fn a_start_leaves_a_file_a_listed_job_has_now() {
    let fixture = SwarmFixture::start().await;
    let (_, contents) = finished(&fixture, &flat(1)).await;
    owe(&fixture, vec![(file(1), FileAction::Trash)]).await;

    let again = start_again(&fixture).await;

    assert_eq!(
        fixture.storage.file(&file(1)).as_ref(),
        Some(&contents[0]),
        "the listed job keeps it"
    );
    assert_eq!(fixture.storage.trashed(&file(1)), None);
    assert_eq!(owed(&*again.state).await, Vec::new());
}

#[tokio::test(start_paused = true)]
async fn a_start_the_disk_refuses_keeps_the_row_with_what_is_pending() {
    let fixture = SwarmFixture::start().await;
    fixture.storage.put_file(placed("album/one.bin"), b"one");
    fixture.storage.put_file(placed("album/two.bin"), b"two");
    let files = vec![
        (placed("album/one.bin"), FileAction::Trash),
        (placed("album/two.bin"), FileAction::Trash),
    ];
    owe(&fixture, files).await;
    fixture.storage.fail_after("trash", 1);

    let again = start_again(&fixture).await;

    let rows = owed(&*again.state).await;
    assert_eq!(rows.len(), 1, "the row stays while a file is pending");
    let states: Vec<FileState> = files_of(&rows[0]).into_iter().map(|file| file.state).collect();
    assert!(matches!(states[0], FileState::Trashed(_)), "{states:?}");
    assert_eq!(states[1], FileState::Pending);
    assert_eq!(
        fixture.storage.file(&placed("album/two.bin")).as_deref(),
        Some(&b"two"[..])
    );
    let left = OwedAtStart {
        left: 1,
        ..OwedAtStart::default()
    };
    assert_eq!(again.engine.owed_at_start(), left);
}
