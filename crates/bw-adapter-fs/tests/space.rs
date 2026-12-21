//! Free space and the volume's name for real folders. The runners' temp
//! folders have no label to rely on, so the name is checked for its shape.

use bw_adapter_fs::FsStorage;
use bw_core::ports::{StorageErrorKind, StoragePort};

#[tokio::test]
async fn a_real_folder_reports_room_and_a_readable_volume_name() {
    let dir = tempfile::tempdir().expect("temp dir");

    let space = FsStorage::new().free_space(dir.path()).await.expect("free space");

    assert!(space.available_bytes > 0, "the temp volume has room");
    assert!(!space.volume.is_empty());
    assert!(!space.volume.starts_with(r"\\?\"), "{}", space.volume);
    assert!(!space.volume.contains(r"\x"), "{}", space.volume);
}

#[tokio::test]
async fn a_folder_in_a_subfolder_is_on_the_same_volume() {
    let dir = tempfile::tempdir().expect("temp dir");
    let inner = dir.path().join("a").join("b");
    std::fs::create_dir_all(&inner).expect("subfolders");
    let storage = FsStorage::new();

    let outer = storage.free_space(dir.path()).await.expect("outer");
    let deep = storage.free_space(&inner).await.expect("inner");

    assert_eq!(outer.volume, deep.volume);
}

#[tokio::test]
async fn a_path_that_is_not_a_folder_has_no_free_space() {
    let dir = tempfile::tempdir().expect("temp dir");
    let file = dir.path().join("file.txt");
    std::fs::write(&file, b"x").expect("file");

    let error = FsStorage::new()
        .free_space(&file)
        .await
        .expect_err("a file is not a folder");

    assert_eq!(error.kind, StorageErrorKind::NotFound);
}
