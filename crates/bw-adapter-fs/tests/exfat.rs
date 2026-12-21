//! Finalize on a real exFAT volume, which on macOS has neither
//! `RENAME_EXCL` nor hard links.

#![cfg(target_os = "macos")]

use std::process::Command;

use bw_adapter_fs::FsStorage;
use bw_core::path::{ConflictPolicy, TargetPath};
use bw_core::ports::{Preallocate, StoragePort};
use bytes::Bytes;

/// A disk image attached for the life of the value.
struct Volume {
    mountpoint: tempfile::TempDir,
    _image: tempfile::TempDir,
}

impl Volume {
    fn exfat() -> Self {
        let image = tempfile::tempdir().expect("temp dir");
        let mountpoint = tempfile::tempdir().expect("temp dir");
        let file = image.path().join("volume.dmg");
        let mut create = Command::new("hdiutil");
        create.args([
            "create", "-quiet", "-size", "16m", "-fs", "ExFAT", "-volname", "BWTEST",
        ]);
        succeed(create.arg(&file));
        let mut attach = Command::new("hdiutil");
        attach.args(["attach", "-quiet", "-nobrowse", "-mountpoint"]);
        succeed(attach.arg(mountpoint.path()).arg(&file));
        Self {
            mountpoint,
            _image: image,
        }
    }
}

impl Drop for Volume {
    fn drop(&mut self) {
        let mut detach = Command::new("hdiutil");
        detach
            .args(["detach", "-quiet", "-force"])
            .arg(self.mountpoint.path());
        // A failed detach only leaves the image attached until reboot.
        let _ = detach.status();
    }
}

fn succeed(command: &mut Command) {
    let status = command.status().expect("run hdiutil");
    assert!(status.success(), "{command:?} failed");
}

#[tokio::test]
async fn finalize_works_on_exfat() {
    let volume = Volume::exfat();
    let downloads = volume.mountpoint.path().join("downloads");
    let trash = volume.mountpoint.path().join("trash");
    for folder in [&downloads, &trash] {
        std::fs::create_dir(folder).expect("folder on the volume");
    }
    let storage = FsStorage::new().with_trash_folder(trash);

    bw_testkit::contract::storage::run(&storage, &downloads).await;

    let target = TargetPath::new(downloads.join("theirs.bin")).expect("absolute");
    std::fs::write(target.as_path(), b"theirs").expect("someone else's file");
    let part = storage
        .prepare(&target, Some(4), Preallocate::Auto)
        .await
        .expect("prepare");
    storage
        .write_at(&part, 0, Bytes::from_static(b"ours"))
        .await
        .expect("write");
    storage
        .finalize(part, ConflictPolicy::Fail)
        .await
        .expect_err("Fail on a taken name");
    assert_eq!(std::fs::read(target.as_path()).expect("read"), b"theirs");
}
