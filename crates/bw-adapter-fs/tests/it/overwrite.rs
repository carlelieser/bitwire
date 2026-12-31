use std::path::Path;

use bw_adapter_fs::FsStorage;
use bw_core::path::{ConflictPolicy, PartHandle, TargetPath};
use bw_core::ports::{Preallocate, StorageErrorKind, StoragePort};
use bytes::Bytes;

async fn part(storage: &FsStorage, target: &TargetPath) -> PartHandle {
    let part = storage
        .prepare(target, Some(4), Preallocate::None)
        .await
        .expect("prepare");
    storage
        .write_at(&part, 0, Bytes::from_static(b"ours"))
        .await
        .expect("write");
    part
}

fn storage(trash: &Path) -> FsStorage {
    FsStorage::new().with_trash_folder(trash.to_owned())
}

#[cfg(unix)]
#[tokio::test]
async fn a_link_with_the_name_goes_to_the_trash_and_what_it_points_to_stays() {
    let (dir, trash, elsewhere) = (tempdir(), tempdir(), tempdir());
    let pointed = elsewhere.path().join("precious.txt");
    std::fs::write(&pointed, b"precious").expect("file");
    let target = TargetPath::new(dir.path().join("file.bin")).expect("absolute");
    std::os::unix::fs::symlink(&pointed, target.as_path()).expect("link");
    let storage = storage(trash.path());

    storage.trash(&target).await.expect("trash");
    let part = part(&storage, &target).await;
    storage
        .finalize(
            part,
            ConflictPolicy::Overwrite,
            bw_core::ports::OriginMark::NoLink,
        )
        .await
        .expect("finalize");

    assert_eq!(std::fs::read(&pointed).expect("pointed"), b"precious");
    assert_eq!(std::fs::read(target.as_path()).expect("placed"), b"ours");
    let link = std::fs::symlink_metadata(trash.path().join("file.bin")).expect("trashed link");
    assert!(link.file_type().is_symlink());
}

#[tokio::test]
async fn a_folder_with_the_name_is_neither_trashed_nor_replaced() {
    let (dir, trash) = (tempdir(), tempdir());
    let target = TargetPath::new(dir.path().join("file.bin")).expect("absolute");
    std::fs::create_dir(target.as_path()).expect("folder");
    std::fs::write(target.as_path().join("inside.txt"), b"inside").expect("file");
    let storage = storage(trash.path());

    let trashed = storage.trash(&target).await.expect_err("a folder");
    let part = part(&storage, &target).await;
    let placed = storage
        .finalize(
            part,
            ConflictPolicy::Overwrite,
            bw_core::ports::OriginMark::NoLink,
        )
        .await
        .expect_err("a folder");

    assert_eq!(trashed.kind, StorageErrorKind::IsFolder);
    assert_eq!(placed.kind, StorageErrorKind::AlreadyExists);
    let inside = target.as_path().join("inside.txt");
    assert_eq!(std::fs::read(inside).expect("inside"), b"inside");
    assert_eq!(std::fs::read(target.part_path()).expect("part kept"), b"ours");
}

fn tempdir() -> tempfile::TempDir {
    tempfile::tempdir().expect("temp dir")
}
