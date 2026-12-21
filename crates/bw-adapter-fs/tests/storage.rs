use bw_adapter_fs::FsStorage;
use bw_core::path::{ConflictPolicy, TargetPath};
use bw_core::ports::{Preallocate, StorageErrorKind, StoragePort, Trashed};
use bytes::Bytes;

#[tokio::test]
async fn fs_storage_meets_the_contract() {
    let dir = tempfile::tempdir().expect("temp dir");
    let trash = tempfile::tempdir().expect("temp dir");
    let storage = FsStorage::new().with_trash_folder(trash.path().to_owned());
    bw_testkit::contract::storage::run(&storage, dir.path()).await;
    let trashed = std::fs::read(trash.path().join("unwanted.iso")).expect("trashed file");
    assert_eq!(trashed, b"first");
    let restored = std::fs::read(dir.path().join("renewed.iso")).expect("restored file");
    assert_eq!(
        restored, b"old",
        "the file that came back is not the one trashed first"
    );
}

#[tokio::test]
async fn a_reopened_part_keeps_its_bytes() {
    let dir = tempfile::tempdir().expect("temp dir");
    let target = TargetPath::new(dir.path().join("resume.bin")).expect("absolute");
    let first = FsStorage::new();
    let part = first
        .prepare(&target, Some(8), Preallocate::Auto)
        .await
        .expect("prepare");
    first
        .write_at(&part, 0, Bytes::from_static(b"KEEP"))
        .await
        .expect("write");
    first.flush(&part).await.expect("flush");
    drop(first);

    let restarted = FsStorage::new();
    let part = restarted
        .prepare(&target, Some(8), Preallocate::Auto)
        .await
        .expect("reopen");
    let kept = restarted.read_at(&part, 0..4).await.expect("read");

    assert_eq!(&kept[..], b"KEEP", "a reopened part lost its bytes");
}

#[tokio::test]
async fn finalize_removes_the_part_file() {
    let dir = tempfile::tempdir().expect("temp dir");
    let target = TargetPath::new(dir.path().join("done.bin")).expect("absolute");
    let storage = FsStorage::new();
    let part = storage
        .prepare(&target, Some(4), Preallocate::Auto)
        .await
        .expect("prepare");
    storage
        .write_at(&part, 0, Bytes::from_static(b"done"))
        .await
        .expect("write");

    let placed = storage
        .finalize(part, ConflictPolicy::Fail)
        .await
        .expect("finalize");

    let names: Vec<_> = std::fs::read_dir(dir.path())
        .expect("list")
        .map(|entry| entry.expect("entry").file_name())
        .collect();
    assert_eq!(names, vec!["done.bin"], "a part file was left behind");
    assert_eq!(std::fs::read(placed.as_path()).expect("read"), b"done");
}

#[tokio::test]
async fn finalize_never_replaces_a_file_it_did_not_make() {
    let dir = tempfile::tempdir().expect("temp dir");
    let target = TargetPath::new(dir.path().join("theirs.bin")).expect("absolute");
    std::fs::write(target.as_path(), b"theirs").expect("someone else's file");
    let storage = FsStorage::new();

    for policy in [ConflictPolicy::Fail, ConflictPolicy::Skip, ConflictPolicy::Rename] {
        let part = storage
            .prepare(&target, Some(4), Preallocate::Auto)
            .await
            .expect("prepare");
        storage
            .write_at(&part, 0, Bytes::from_static(b"ours"))
            .await
            .expect("write");
        let placed = storage
            .finalize(part, policy)
            .await
            .map(|path| path.as_path().to_owned());

        assert_ne!(
            placed.ok().as_deref(),
            Some(target.as_path()),
            "{policy:?} took the name"
        );
        let kept = std::fs::read(target.as_path()).expect("read");
        assert_eq!(
            kept, b"theirs",
            "{policy:?} replaced a file finalize did not make"
        );
    }
}

#[tokio::test]
async fn a_target_open_twice_is_refused() {
    let dir = tempfile::tempdir().expect("temp dir");
    let target = TargetPath::new(dir.path().join("twice.bin")).expect("absolute");
    let storage = FsStorage::new();
    storage
        .prepare(&target, None, Preallocate::Auto)
        .await
        .expect("first prepare");

    let error = storage
        .prepare(&target, None, Preallocate::Auto)
        .await
        .expect_err("second prepare of an open target");

    assert_eq!(error.kind, StorageErrorKind::AlreadyExists);
}

#[tokio::test]
async fn prepare_creates_a_missing_folder() {
    let dir = tempfile::tempdir().expect("temp dir");
    let target = TargetPath::new(dir.path().join("new/nested/file.bin")).expect("absolute");
    let storage = FsStorage::new();

    let part = storage
        .prepare(&target, Some(1), Preallocate::Auto)
        .await
        .expect("prepare");

    storage
        .write_at(&part, 0, Bytes::from_static(b"x"))
        .await
        .expect("write into the new folder");
}

#[tokio::test]
#[ignore = "leaves a file in the real Trash on macOS"]
async fn the_system_trash_takes_a_file_and_gives_it_back() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("bitwire-trash-test.txt");
    std::fs::write(&path, b"safe to delete").expect("write");
    let target = TargetPath::new(path.clone()).expect("absolute");
    let storage = FsStorage::new();

    let trashed = storage.trash(&target).await.expect("trash");

    assert!(!path.exists());
    if cfg!(target_os = "macos") {
        assert_eq!(trashed, Trashed::Final);
        return;
    }
    let Trashed::Restorable(trashed) = trashed else {
        panic!("the Trash did not say how to give the file back");
    };
    storage.restore(&trashed, &target).await.expect("restore");
    assert_eq!(std::fs::read(&path).expect("restored"), b"safe to delete");
}

#[tokio::test]
async fn a_file_is_not_a_download_folder() {
    let dir = tempfile::tempdir().expect("temp dir");
    let file = dir.path().join("file.bin");
    std::fs::write(&file, b"x").expect("file");

    let checked = FsStorage::new().check_folder(&file).await;

    assert_eq!(
        checked.map_err(|error| error.kind),
        Err(StorageErrorKind::NotFound)
    );
}

#[cfg(unix)]
#[tokio::test]
async fn a_read_only_folder_is_refused_and_left_clean() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().expect("temp dir");
    std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o555)).expect("lock folder");
    let storage = FsStorage::new();
    let is_exempt = std::fs::File::create(dir.path().join("probe")).is_ok();

    let checked = storage.check_folder(dir.path()).await;

    std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o755)).expect("unlock folder");
    if !is_exempt {
        assert_eq!(
            checked.map_err(|error| error.kind),
            Err(StorageErrorKind::PermissionDenied)
        );
        assert_eq!(std::fs::read_dir(dir.path()).expect("list").count(), 0);
    }
}
