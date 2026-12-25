use bw_adapter_fs::FsStorage;
use bw_core::path::{ConflictPolicy, TargetPath};
use bw_core::ports::{Beneath, Preallocate, StorageErrorKind, StoragePort};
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
async fn fs_storage_opens_only_beneath_a_folder() {
    let dir = tempfile::tempdir().expect("temp dir");
    let outside = tempfile::tempdir().expect("outside dir");
    let sandbox = bw_testkit::contract::storage::beneath::Sandbox {
        root: dir.path(),
        outside: outside.path(),
        link_folder: &link_folder,
        link_file: &link_file,
    };
    bw_testkit::contract::storage::beneath::run(&FsStorage::new(), &sandbox).await;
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
async fn a_file_is_not_a_download_folder() {
    let dir = tempfile::tempdir().expect("temp dir");
    let file = dir.path().join("file.bin");
    std::fs::write(&file, b"x").expect("file");

    let checked = FsStorage::new().check_folder(&file).await;

    assert_eq!(
        checked.map_err(|error| error.kind),
        Err(StorageErrorKind::NotADirectory)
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

/// A link to a folder: a symlink on Unix, a directory junction on Windows,
/// which needs no privilege.
#[cfg(unix)]
fn link_folder(at: &std::path::Path, points_to: &std::path::Path) {
    std::os::unix::fs::symlink(points_to, at).expect("link");
}

#[cfg(windows)]
fn link_folder(at: &std::path::Path, points_to: &std::path::Path) {
    let points_to = at.parent().expect("a link has a folder").join(points_to);
    let made = std::process::Command::new("cmd")
        .arg("/C")
        .arg("mklink")
        .arg("/J")
        .arg(at)
        .arg(points_to)
        .output()
        .expect("mklink runs");
    assert!(made.status.success(), "no junction at {}: {made:?}", at.display());
}

#[cfg(unix)]
#[expect(clippy::unnecessary_wraps, reason = "Windows may refuse a file link")]
fn link_file(at: &std::path::Path, points_to: &std::path::Path) -> Result<(), String> {
    link_folder(at, points_to);
    Ok(())
}

/// A file symlink, which Windows makes only with a privilege or Developer
/// Mode; without one, the cases that need it report that they were skipped.
#[cfg(windows)]
fn link_file(at: &std::path::Path, points_to: &std::path::Path) -> Result<(), String> {
    const ERROR_PRIVILEGE_NOT_HELD: i32 = 1314;
    match std::os::windows::fs::symlink_file(points_to, at) {
        Ok(()) => Ok(()),
        Err(error) if error.raw_os_error() == Some(ERROR_PRIVILEGE_NOT_HELD) => {
            Err("Windows refused a file symlink: no symlink privilege".to_owned())
        }
        Err(error) => panic!("no link at {}: {error}", at.display()),
    }
}

/// A part with another name, a hard link to a file elsewhere on the
/// volume, is never written into, so that file stays as it was (A-70).
#[tokio::test]
async fn a_part_that_is_a_hard_link_is_never_written() {
    let dir = tempfile::tempdir().expect("temp dir");
    let elsewhere = dir.path().join("elsewhere.bin");
    std::fs::write(&elsewhere, b"SOMEONE ELSE'S").expect("write");
    let folder = dir.path().join("downloads");
    std::fs::create_dir(&folder).expect("folder");
    std::fs::hard_link(&elsewhere, folder.join("f.bin.bwpart")).expect("hard link");
    let storage = FsStorage::new();

    let opened = storage
        .prepare_beneath(&Beneath::new(&folder, "f.bin"), Some(4), Preallocate::Full)
        .await;

    assert_eq!(
        opened.err().map(|error| error.kind),
        Some(StorageErrorKind::PartLinked)
    );
    assert_eq!(std::fs::read(&elsewhere).expect("read"), b"SOMEONE ELSE'S");
}
