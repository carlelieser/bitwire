//! A link at a job's name holds it as a file does, wherever it points, so
//! no policy mistakes the name for free before fetching.

#![cfg(unix)]

use bw_adapter_fs::FsStorage;
use bw_core::path::TargetPath;
use bw_core::ports::StoragePort;

#[tokio::test]
async fn a_link_that_points_nowhere_holds_its_name() {
    let dir = tempfile::tempdir().expect("temp dir");
    let target = TargetPath::new(dir.path().join("file.bin")).expect("absolute");
    std::os::unix::fs::symlink(dir.path().join("gone.bin"), target.as_path()).expect("link");

    let is_taken = FsStorage::new().exists(&target).await.expect("exists");

    assert!(is_taken);
}
