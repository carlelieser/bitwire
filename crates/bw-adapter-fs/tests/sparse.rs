//! A part file on Windows is sparse under `auto` and is not under `full`
//! (ARCHITECTURE §7.5). The runners' temp folders are NTFS or ReFS, which
//! both support sparse files, so a plain resize cannot pass.

#![cfg(windows)]

use std::os::windows::fs::MetadataExt;
use std::path::Path;

use bw_adapter_fs::FsStorage;
use bw_core::path::TargetPath;
use bw_core::ports::{Preallocate, StoragePort};

const FILE_ATTRIBUTE_SPARSE_FILE: u32 = 0x200;
const SIZE: u64 = 4 * 1024 * 1024;

fn is_sparse(path: &Path) -> bool {
    let attributes = std::fs::metadata(path).expect("metadata").file_attributes();
    attributes & FILE_ATTRIBUTE_SPARSE_FILE != 0
}

async fn part_of(mode: Preallocate) -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().expect("temp dir");
    let target = TargetPath::new(dir.path().join("big.bin")).expect("target path");
    FsStorage::new()
        .prepare(&target, Some(SIZE), mode)
        .await
        .expect("prepare");
    let part = dir.path().join("big.bin.bwpart");
    (dir, part)
}

#[tokio::test]
async fn auto_makes_the_part_file_sparse_at_its_full_size() {
    let (_dir, part) = part_of(Preallocate::Auto).await;

    assert!(is_sparse(&part), "the part file is not marked sparse");
    assert_eq!(std::fs::metadata(&part).expect("metadata").len(), SIZE);
}

#[tokio::test]
async fn full_reserves_the_space_instead_of_making_a_sparse_file() {
    let (_dir, part) = part_of(Preallocate::Full).await;

    assert!(!is_sparse(&part), "a full reservation must not be sparse");
    assert_eq!(std::fs::metadata(&part).expect("metadata").len(), SIZE);
}
