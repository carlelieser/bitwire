//! Targets a real volume will not let go of or take: each refusal is typed,
//! and neither the file nor the part is lost. Unix permissions and the
//! macOS lock flag; Windows read-only and open files are listed in TODO.

#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use bw_adapter_fs::FsStorage;
use bw_core::path::{ConflictPolicy, TargetPath};
use bw_core::ports::{Preallocate, StorageErrorKind, StoragePort};
use bytes::Bytes;

fn storage(trash: &Path) -> FsStorage {
    FsStorage::new().with_trash_folder(trash.to_owned())
}

fn tempdir() -> tempfile::TempDir {
    tempfile::tempdir().expect("temp dir")
}

fn set_mode(folder: &Path, mode: u32) {
    std::fs::set_permissions(folder, std::fs::Permissions::from_mode(mode)).expect("chmod");
}

#[tokio::test]
async fn a_folder_no_file_can_leave_refuses_the_trash_and_the_move() {
    let (dir, trash) = (tempdir(), tempdir());
    let theirs = TargetPath::new(dir.path().join("theirs.bin")).expect("absolute");
    std::fs::write(theirs.as_path(), b"theirs").expect("file");
    let ours = TargetPath::new(dir.path().join("ours.bin")).expect("absolute");
    let storage = storage(trash.path());
    let part = storage
        .prepare(&ours, Some(4), Preallocate::None)
        .await
        .expect("prepare");
    storage
        .write_at(&part, 0, Bytes::from_static(b"ours"))
        .await
        .expect("write");
    set_mode(dir.path(), 0o555);

    let trashed = storage.trash(&theirs).await;
    let placed = storage.finalize(part, ConflictPolicy::Fail).await;
    set_mode(dir.path(), 0o755);

    let trash_refusal = trashed.expect_err("the folder keeps its files").kind;
    assert_eq!(trash_refusal, StorageErrorKind::PermissionDenied);
    let move_refusal = placed.expect_err("the folder takes no file").kind;
    assert_eq!(move_refusal, StorageErrorKind::PermissionDenied);
    assert_eq!(std::fs::read(theirs.as_path()).expect("theirs"), b"theirs");
    assert_eq!(std::fs::read(ours.part_path()).expect("part kept"), b"ours");
}

#[cfg(target_os = "macos")]
#[tokio::test]
async fn a_locked_file_stays_out_of_the_trash() {
    let (dir, trash) = (tempdir(), tempdir());
    let theirs = TargetPath::new(dir.path().join("theirs.bin")).expect("absolute");
    std::fs::write(theirs.as_path(), b"theirs").expect("file");
    let lock = |flag: &str| {
        let status = std::process::Command::new("/usr/bin/chflags")
            .args([flag, &theirs.as_path().display().to_string()])
            .status()
            .expect("chflags");
        assert!(status.success());
    };
    lock("uchg");

    let trashed = storage(trash.path()).trash(&theirs).await;
    lock("nouchg");

    assert_eq!(
        trashed.expect_err("a locked file").kind,
        StorageErrorKind::PermissionDenied
    );
    assert_eq!(std::fs::read(theirs.as_path()).expect("theirs"), b"theirs");
}
