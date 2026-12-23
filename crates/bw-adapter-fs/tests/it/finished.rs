//! A finished file opens with its size, modification time, and identity
//! as the system has them, so the engine can tell a file someone replaced.

use bw_adapter_fs::FsStorage;
use bw_core::ports::StoragePort;

#[tokio::test]
async fn a_finished_file_opens_with_its_size_and_time() {
    let dir = tempfile::tempdir().expect("temp dir");
    std::fs::create_dir(dir.path().join("disc")).expect("folder");
    let file = dir.path().join("disc").join("one.iso");
    std::fs::write(&file, b"finished").expect("write");
    let storage = FsStorage::new();

    let opened = storage.open_finished(dir.path(), "disc/one.iso").await;

    let opened = opened.expect("open_finished");
    let metadata = std::fs::metadata(&file).expect("metadata");
    assert_eq!(opened.size, 8);
    assert_eq!(opened.modified, metadata.modified().expect("modified"));
    storage.close(opened.handle).await.expect("close");
}

/// Another program that puts a file of the same size in its place and
/// sets its modification time back is still seen: the file is another.
#[tokio::test]
async fn a_same_size_replacement_that_kept_the_time_is_seen() {
    let dir = tempfile::tempdir().expect("temp dir");
    let file = dir.path().join("one.iso");
    std::fs::write(&file, b"finished").expect("write");
    let storage = FsStorage::new();
    let first = storage.open_finished(dir.path(), "one.iso").await;
    let first = first.expect("open_finished");
    storage.close(first.handle).await.expect("close");
    let swapped = dir.path().join("swapped.iso");
    std::fs::write(&swapped, b"replaced").expect("write the replacement");
    let replacement = std::fs::File::options().write(true).open(&swapped).expect("open");
    replacement
        .set_modified(first.modified)
        .expect("set the time back");
    drop(replacement);
    std::fs::rename(&swapped, &file).expect("put it in place");

    let replaced = storage.open_finished(dir.path(), "one.iso").await;

    let replaced = replaced.expect("open_finished");
    storage.close(replaced.handle).await.expect("close");
    assert_eq!((replaced.size, replaced.modified), (first.size, first.modified));
    assert_ne!(replaced.identity, first.identity);
}
