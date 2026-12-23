//! `open_finished` reads a finished file as a seeding torrent does, and
//! its handle never writes, moves, or deletes the file.

use std::path::Path;

use bw_core::path::{ConflictPolicy, TargetPath};
use bw_core::ports::{StorageErrorKind, StoragePort};
use bytes::Bytes;

use super::{part_with, target};

pub(super) async fn run(storage: &dyn StoragePort, root: &Path) {
    let file = target(root, "seeded.iso");
    let part = part_with(storage, &file, b"SEEDED").await;
    storage
        .finalize(part, ConflictPolicy::Fail)
        .await
        .expect("finalize");
    a_finished_file_reads_back(storage, &file).await;
    its_handle_only_reads(storage, &file).await;
    only_a_finished_file_opens(storage, root).await;
}

async fn a_finished_file_reads_back(storage: &dyn StoragePort, file: &TargetPath) {
    let handle = storage.open_finished(file).await.expect("open_finished");
    let read = storage.read_at(&handle, 1..5).await.expect("read_at");
    assert_eq!(&read[..], b"EEDE", "a finished file read other bytes");
    storage.flush(&handle).await.expect("flush");
    storage.close(handle).await.expect("close");
    assert_eq!(storage.exists(file).await, Ok(true), "closing took the file away");
}

async fn its_handle_only_reads(storage: &dyn StoragePort, file: &TargetPath) {
    let handle = storage.open_finished(file).await.expect("open_finished");
    let write = storage.write_at(&handle, 0, Bytes::from_static(b"X")).await;
    assert_eq!(
        write.map_err(|error| error.kind),
        Err(StorageErrorKind::PermissionDenied),
        "a finished file was written"
    );
    let refusals = [
        storage
            .finalize(handle, ConflictPolicy::Overwrite)
            .await
            .map(drop),
        storage.discard(handle).await,
    ];
    for refusal in refusals {
        assert_eq!(
            refusal.map_err(|error| error.kind),
            Err(StorageErrorKind::PermissionDenied),
            "a finished file was moved or deleted"
        );
    }
    let read = storage.read_at(&handle, 0..6).await.expect("read after refusals");
    assert_eq!(&read[..], b"SEEDED", "a refusal changed the file");
    storage.close(handle).await.expect("close");
    assert_eq!(
        storage.exists(file).await,
        Ok(true),
        "a refusal took the file away"
    );
}

async fn only_a_finished_file_opens(storage: &dyn StoragePort, root: &Path) {
    let part = part_with(storage, &target(root, "unfinished.iso"), b"PART").await;
    let cases = [
        (target(root, "unfinished.iso"), StorageErrorKind::NotFound),
        (target(root, "never-there.iso"), StorageErrorKind::NotFound),
        (
            TargetPath::new(root.to_owned()).expect("contract root must be absolute"),
            StorageErrorKind::IsFolder,
        ),
    ];
    for (file, kind) in cases {
        let opened = storage.open_finished(&file).await;
        assert_eq!(
            opened.map(drop).map_err(|error| error.kind),
            Err(kind),
            "{} opened as a finished file",
            file.as_path().display()
        );
    }
    storage.discard(part).await.expect("discard");
}
