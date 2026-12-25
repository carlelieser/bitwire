//! A removed torrent's folders go last, deepest first, each only once
//! empty (ARCHITECTURE §9.2, A-113): one holding a file the torrent did
//! not make stays, with the folders above it, and is reported.

use bw_core::ports::StorageErrorKind;

use crate::support::journal::{TRASH, finished, folder_ops};
use crate::support::swarm::{SwarmFixture, placed};

fn two_discs() -> Vec<Vec<String>> {
    let path = |disc: &str, name: &str| vec![disc.to_owned(), name.to_owned()];
    vec![path("disc1", "a.bin"), path("disc2", "b.bin")]
}

#[tokio::test(start_paused = true)]
async fn an_emptied_torrent_s_folders_go_deepest_first() {
    let fixture = SwarmFixture::start().await;
    let (id, _) = finished(&fixture, &two_discs()).await;

    let removed = fixture.engine.remove_jobs(&[id], TRASH).await.expect("remove");

    assert_eq!(removed.data_kept, []);
    let removed_folders = [placed("album/disc2"), placed("album/disc1"), placed("album")];
    assert_eq!(
        folder_ops(&fixture),
        removed_folders.map(|folder| (folder, Ok(())))
    );
}

#[tokio::test(start_paused = true)]
async fn a_foreign_file_keeps_its_folders_and_is_reported() {
    let fixture = SwarmFixture::start().await;
    let (id, contents) = finished(&fixture, &two_discs()).await;
    let mine = placed("album/disc1/mine.txt");
    fixture.storage.put_file(&mine, b"mine");

    let removed = fixture.engine.remove_jobs(&[id], TRASH).await.expect("remove");

    assert_eq!(removed.data_kept, [(id, StorageErrorKind::NotEmpty)]);
    let not_empty = Err(StorageErrorKind::NotEmpty);
    let expected = [
        (placed("album/disc2"), Ok(())),
        (placed("album/disc1"), not_empty),
        (placed("album"), not_empty),
    ];
    assert_eq!(folder_ops(&fixture), expected);
    assert_eq!(fixture.storage.file(&mine).as_deref(), Some(&b"mine"[..]));
    let went = fixture.storage.trashed(&placed("album/disc1/a.bin"));
    assert_eq!(
        went.as_ref(),
        Some(&contents[0]),
        "the torrent's own file still goes"
    );
}
