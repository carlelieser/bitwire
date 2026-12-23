//! The memory storage keeps a part's bytes as a disk does: a discard takes
//! them away from every handle on the target, and a process that ends
//! leaves its open parts' bytes for the next to pick up.

use std::path::{Path, PathBuf};

use bw_core::path::TargetPath;
use bw_core::ports::{Preallocate, StoragePort};
use bw_testkit::fakes::MemoryStorage;
use bytes::Bytes;

fn root() -> PathBuf {
    std::env::temp_dir().join("bitwire-memory-storage")
}

fn target(root: &Path) -> TargetPath {
    TargetPath::new(root.join("shared.iso")).expect("absolute")
}

#[tokio::test]
async fn a_discard_takes_the_part_from_a_handle_still_open_on_it() {
    let root = root();
    let storage = MemoryStorage::default().with_folder(&root);
    let target = target(&root);
    let writer = storage
        .prepare(&target, None, Preallocate::None)
        .await
        .expect("prepare");
    storage
        .write_at(&writer, 0, Bytes::from_static(b"bytes"))
        .await
        .expect("write");

    let other = storage
        .prepare(&target, None, Preallocate::None)
        .await
        .expect("prepare");
    storage.discard(other).await.expect("discard");
    storage
        .write_at(&writer, 5, Bytes::from_static(b"more"))
        .await
        .expect("write");
    storage.close(writer).await.expect("close");

    assert_eq!(storage.part_size(&target).await.expect("part_size"), None);
    assert!(storage.parts().is_empty());
}

#[tokio::test]
async fn an_ended_process_leaves_its_open_parts_on_disk() {
    let root = root();
    let storage = MemoryStorage::default().with_folder(&root);
    let target = target(&root);
    let writer = storage
        .prepare(&target, None, Preallocate::None)
        .await
        .expect("prepare");
    storage
        .write_at(&writer, 0, Bytes::from_static(b"bytes"))
        .await
        .expect("write");

    storage.close_all();

    assert_eq!(storage.part_size(&target).await.expect("part_size"), Some(5));
    let unknown = storage.write_at(&writer, 5, Bytes::from_static(b"x")).await;
    assert!(unknown.is_err(), "the ended process's handle is gone");
}
