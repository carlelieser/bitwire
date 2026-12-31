use std::path::Path;

use bw_adapter_fs::FsStorage;
use bw_core::path::TargetPath;
use bw_core::ports::{Preallocate, StoragePort};
use bytes::Bytes;

fn target(dir: &Path, name: &str) -> TargetPath {
    TargetPath::new(dir.join(name)).expect("absolute")
}

#[tokio::test]
async fn many_tasks_writing_at_once_produce_the_whole_file() {
    let dir = tempfile::tempdir().expect("temp dir");
    let storage = std::sync::Arc::new(FsStorage::new());
    let size = 8 * 1024 * 1024u64;
    let part = storage
        .prepare(&target(dir.path(), "big.bin"), Some(size), Preallocate::Auto)
        .await
        .expect("prepare");
    let chunk = 64 * 1024u64;

    let tasks: Vec<_> = (0..4u64)
        .map(|lane| {
            let storage = std::sync::Arc::clone(&storage);
            tokio::spawn(async move {
                for offset in (lane * size / 4..(lane + 1) * size / 4).step_by(chunk as usize) {
                    let fill = u8::try_from(offset / chunk % 251).expect("fits");
                    storage
                        .write_at(&part, offset, Bytes::from(vec![fill; chunk as usize]))
                        .await
                        .expect("write");
                }
            })
        })
        .collect();
    for task in tasks {
        task.await.expect("writer task");
    }
    storage.flush(&part).await.expect("flush");

    let data = storage.read_at(&part, 0..size).await.expect("read");
    for (index, block) in data.chunks(chunk as usize).enumerate() {
        let fill = u8::try_from(index % 251).expect("fits");
        assert!(
            block.iter().all(|byte| *byte == fill),
            "block {index} holds the wrong bytes"
        );
    }
}

#[tokio::test]
async fn a_failed_background_write_is_reported_and_stops_the_part() {
    let dir = tempfile::tempdir().expect("temp dir");
    let storage = FsStorage::new();
    let part = storage
        .prepare(&target(dir.path(), "bad.bin"), Some(4), Preallocate::Auto)
        .await
        .expect("prepare");

    storage
        .write_at(&part, i64::MAX as u64, Bytes::from_static(b"past every limit"))
        .await
        .expect("queued before the disk refuses it");

    let flushed = storage
        .flush(&part)
        .await
        .expect_err("the refused write must surface");
    assert_eq!(flushed.operation, "write_at");
    let next = storage.write_at(&part, 0, Bytes::from_static(b"more")).await;
    assert!(next.is_err(), "a failed part accepts no more writes");
}

#[tokio::test]
async fn a_finalized_part_holds_every_queued_write() {
    let dir = tempfile::tempdir().expect("temp dir");
    let storage = FsStorage::new();
    let part = storage
        .prepare(&target(dir.path(), "done.bin"), Some(6), Preallocate::Auto)
        .await
        .expect("prepare");
    storage
        .write_at(&part, 3, Bytes::from_static(b"def"))
        .await
        .expect("write");
    storage
        .write_at(&part, 0, Bytes::from_static(b"abc"))
        .await
        .expect("write");

    let placed = storage
        .finalize(
            part,
            bw_core::path::ConflictPolicy::Fail,
            bw_core::ports::OriginMark::NoLink,
        )
        .await
        .expect("finalize");

    assert_eq!(std::fs::read(placed.as_path()).expect("read"), b"abcdef");
}

#[cfg(unix)]
fn allocated(path: &Path) -> u64 {
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata(path).expect("metadata").blocks() * 512
}

#[cfg(unix)]
#[tokio::test]
async fn auto_and_full_reserve_the_whole_size_up_front() {
    let dir = tempfile::tempdir().expect("temp dir");
    let size = 4 * 1024 * 1024;
    for (mode, name) in [(Preallocate::Auto, "auto.bin"), (Preallocate::Full, "full.bin")] {
        let storage = FsStorage::new();
        let part = storage
            .prepare(&target(dir.path(), name), Some(size), mode)
            .await
            .expect("prepare");

        let path = dir.path().join(format!("{name}.bwpart"));
        assert_eq!(std::fs::metadata(&path).expect("metadata").len(), size);
        assert!(
            allocated(&path) >= size,
            "{mode:?} reserved {} of {size} bytes",
            allocated(&path)
        );
        storage.discard(part).await.expect("discard");
    }
}

#[tokio::test]
async fn none_lets_the_file_grow_as_bytes_arrive() {
    let dir = tempfile::tempdir().expect("temp dir");
    let storage = FsStorage::new();

    let part = storage
        .prepare(
            &target(dir.path(), "grow.bin"),
            Some(1024 * 1024),
            Preallocate::None,
        )
        .await
        .expect("prepare");

    let path = dir.path().join("grow.bin.bwpart");
    assert_eq!(std::fs::metadata(&path).expect("metadata").len(), 0);
    storage
        .write_at(&part, 0, Bytes::from_static(b"abc"))
        .await
        .expect("write");
    storage.flush(&part).await.expect("flush");
    assert_eq!(std::fs::metadata(&path).expect("metadata").len(), 3);
}
