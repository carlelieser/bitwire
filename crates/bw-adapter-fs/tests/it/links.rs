//! A link at a job's name holds it as a file does, wherever it points, so
//! no policy mistakes the name for free before fetching, and is never
//! followed to read a finished file.

#![cfg(unix)]

use bw_adapter_fs::FsStorage;
use bw_core::path::TargetPath;
use bw_core::ports::{StorageErrorKind, StoragePort};

#[tokio::test]
async fn a_link_that_points_nowhere_holds_its_name() {
    let dir = tempfile::tempdir().expect("temp dir");
    let target = TargetPath::new(dir.path().join("file.bin")).expect("absolute");
    std::os::unix::fs::symlink(dir.path().join("gone.bin"), target.as_path()).expect("link");

    let is_taken = FsStorage::new().exists(&target).await.expect("exists");

    assert!(is_taken);
}

/// A seeding torrent reads only what it put in the job's folder: a link
/// planted at a file's name, to a file or a folder outside, is not read.
#[tokio::test]
async fn a_finished_file_behind_a_link_is_not_opened() {
    let dir = tempfile::tempdir().expect("temp dir");
    let outside = tempfile::tempdir().expect("outside dir");
    let secret = outside.path().join("secret.txt");
    std::fs::write(&secret, b"private").expect("write");
    let storage = FsStorage::new();
    for pointed in [secret, outside.path().to_owned()] {
        let target = TargetPath::new(dir.path().join("seeded.bin")).expect("absolute");
        std::os::unix::fs::symlink(&pointed, target.as_path()).expect("link");

        let opened = storage.open_finished(&target).await;

        assert_eq!(
            opened.map(drop).map_err(|error| error.kind),
            Err(StorageErrorKind::NotFound)
        );
        std::fs::remove_file(target.as_path()).expect("remove link");
    }
}
