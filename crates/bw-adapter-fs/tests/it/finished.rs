//! A finished file opens with its size and modification time as the
//! system has them, so the engine can tell a file someone replaced.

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
