//! A torrent's removal journals each file (ARCHITECTURE §9.2, A-113): its
//! files are owed from the commit on and each is recorded as it goes, so
//! a start after a kill finishes the rest, and Undo after a refusal brings
//! back only what went.

use bw_app::OwedAtStart;
use bw_core::ids::JobId;
use bw_core::job::State;
use bw_core::ports::{FileAction, FileState, StorageErrorKind};

use crate::support::journal::{TRASH, file, files_of, finished, flat, owed, start_again};
use crate::support::swarm::SwarmFixture;

#[tokio::test(start_paused = true)]
async fn a_torrent_owes_each_file_from_the_commit_on() {
    let fixture = SwarmFixture::start().await;
    let (id, _) = finished(&fixture, &flat(2)).await;
    fixture.storage.hold_next_trash();
    let engine = fixture.engine.clone();
    let removing = tokio::spawn(async move { engine.remove_jobs(&[id], TRASH).await });
    fixture.storage.trash_held().await;

    let rows = owed(&*fixture.state).await;
    assert_eq!(rows.iter().map(|row| row.job).collect::<Vec<_>>(), [id]);
    let files = files_of(&rows[0]);
    let actions: Vec<FileAction> = files.iter().map(|file| file.action).collect();
    assert_eq!(
        actions,
        [FileAction::Trash, FileAction::Trash, FileAction::Delete]
    );
    assert_eq!(files[0].path, file(1));
    assert!(
        files.iter().all(|file| file.state == FileState::Pending),
        "{files:?}"
    );
    fixture.storage.release_trash();
    removing.await.expect("task").expect("remove");

    assert_eq!(
        owed(&*fixture.state).await,
        Vec::new(),
        "nothing is owed once done"
    );
}

#[tokio::test(start_paused = true)]
async fn a_start_after_a_kill_finishes_files_four_to_ten() {
    let fixture = SwarmFixture::start().await;
    let (id, contents) = finished(&fixture, &flat(10)).await;
    fixture.storage.hold_trash_after(3);
    let engine = fixture.engine.clone();
    drop(tokio::spawn(
        async move { engine.remove_jobs(&[id], TRASH).await },
    ));
    fixture.storage.trash_held().await;
    let rows = owed(&*fixture.state).await;
    assert_eq!(rows.len(), 1, "the torrent's work is owed");
    let files = files_of(&rows[0]);
    let states: Vec<bool> = files
        .iter()
        .map(|file| matches!(file.state, FileState::Trashed(Some(_))))
        .collect();
    assert_eq!(
        states[..4],
        [true, true, true, false],
        "each file is recorded as it goes"
    );

    // The process ends here: the fourth file's move never reaches the disk.
    let again = start_again(&fixture).await;

    for (n, bytes) in (1..).zip(&contents) {
        assert_eq!(fixture.storage.file(&file(n)), None, "f{n} is left with no job");
        assert_eq!(fixture.storage.trashed(&file(n)).as_ref(), Some(bytes), "f{n}");
    }
    let done = OwedAtStart {
        done: 1,
        ..OwedAtStart::default()
    };
    assert_eq!(again.engine.owed_at_start(), done);
    assert_eq!(owed(&*again.state).await, Vec::new(), "no row is left");
}

#[tokio::test(start_paused = true)]
async fn undo_after_a_refusal_part_way_brings_back_files_one_to_three() {
    let fixture = SwarmFixture::start().await;
    let (id, contents) = finished(&fixture, &flat(10)).await;
    fixture.storage.fail_after("trash", 3);

    let removed = fixture.engine.remove_jobs(&[id], TRASH).await.expect("remove");

    assert_eq!(removed.data_kept, [(id, StorageErrorKind::Other)]);
    let in_trash: Vec<bool> = (1..=10)
        .map(|n| fixture.storage.trashed(&file(n)).is_some())
        .collect();
    assert_eq!(in_trash[..4], [true, true, true, false]);
    assert_eq!(
        owed(&*fixture.state).await,
        Vec::new(),
        "what stayed is owed no more"
    );
    let undo = removed.undo.expect("it can be undone");
    let restored = fixture.engine.restore(undo).await.expect("restore");
    assert_eq!(
        restored.files_not_restored,
        Vec::<JobId>::new(),
        "only what went comes back"
    );
    for (n, bytes) in (1..).zip(&contents) {
        assert_eq!(fixture.storage.file(&file(n)).as_ref(), Some(bytes), "f{n}");
    }
    let back = fixture.engine.job(id).await.expect("listed again");
    assert_eq!(back.state, State::Complete);
}
