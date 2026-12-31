//! Finalize on a real exFAT volume, which on macOS has neither
//! `RENAME_EXCL` nor hard links.

#![cfg(target_os = "macos")]

use crate::support::Volume;
use bw_adapter_fs::FsStorage;
use bw_core::path::{ConflictPolicy, TargetPath};
use bw_core::ports::{Preallocate, StoragePort};
use bytes::Bytes;

#[tokio::test]
async fn finalize_works_on_exfat() {
    let volume = Volume::attach("ExFAT");
    let downloads = volume.path().join("downloads");
    let trash = volume.path().join("trash");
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
        .finalize(part, ConflictPolicy::Fail, bw_core::ports::OriginMark::NoLink)
        .await
        .expect_err("Fail on a taken name");
    assert_eq!(std::fs::read(target.as_path()).expect("read"), b"theirs");
}
