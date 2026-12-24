//! `open_finished` reads a finished file below a job's folder as a
//! seeding torrent does, says how large it is and which file it is, takes
//! only a path below the folder, and its handle never writes, moves, or
//! deletes the file.

use std::path::Path;

use bw_core::path::{ConflictPolicy, TargetPath};
use bw_core::ports::{StorageErrorKind, StoragePort};
use bytes::Bytes;

use super::{part_with, target};

pub(super) async fn run(storage: &dyn StoragePort, root: &Path) {
    let file = target(root, "seeded/disc/one.iso");
    let part = part_with(storage, &file, b"SEEDED").await;
    storage
        .finalize(part, ConflictPolicy::Fail)
        .await
        .expect("finalize");
    a_finished_file_reads_back(storage, root, &file).await;
    its_handle_only_reads(storage, root, &file).await;
    a_replaced_file_is_told_apart(storage, root, &file).await;
    only_a_finished_file_opens(storage, root).await;
}

async fn a_finished_file_reads_back(storage: &dyn StoragePort, root: &Path, file: &TargetPath) {
    let opened = storage
        .open_finished(root, "seeded/disc/one.iso")
        .await
        .expect("open_finished");
    assert_eq!(opened.size, 6, "the size as opened");
    let again = storage.open_finished(root, "seeded/disc/one.iso").await;
    let again = again.expect("open_finished again");
    assert_eq!(again.modified, opened.modified, "an unchanged file changed time");
    assert_eq!(
        again.identity, opened.identity,
        "an unchanged file changed identity"
    );
    storage.close(again.handle).await.expect("close");
    let read = storage.read_at(&opened.handle, 1..5).await.expect("read_at");
    assert_eq!(&read[..], b"EEDE", "a finished file read other bytes");
    let size = storage.part_size(file).await.expect("part_size");
    assert_eq!(size, None, "an open finished file read as a part");
    storage.flush(&opened.handle).await.expect("flush");
    storage.close(opened.handle).await.expect("close");
    assert_eq!(storage.exists(file).await, Ok(true), "closing took the file away");
}

async fn its_handle_only_reads(storage: &dyn StoragePort, root: &Path, file: &TargetPath) {
    let opened = storage.open_finished(root, "seeded/disc/one.iso").await;
    let handle = opened.expect("open_finished").handle;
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

/// A file of the same size put in its place, as another program might,
/// is another file, whatever its modification time.
async fn a_replaced_file_is_told_apart(storage: &dyn StoragePort, root: &Path, file: &TargetPath) {
    let first = storage.open_finished(root, "seeded/disc/one.iso").await;
    let first = first.expect("open_finished");
    storage.close(first.handle).await.expect("close");
    storage.trash(file).await.expect("trash");
    let part = part_with(storage, file, b"SWAPPD").await;
    storage
        .finalize(part, ConflictPolicy::Fail)
        .await
        .expect("replace");

    let replaced = storage.open_finished(root, "seeded/disc/one.iso").await;

    let replaced = replaced.expect("open_finished");
    storage.close(replaced.handle).await.expect("close");
    assert_eq!(replaced.size, first.size, "the replacement is as large");
    assert_ne!(
        replaced.identity, first.identity,
        "a replaced file kept its identity"
    );
}

async fn only_a_finished_file_opens(storage: &dyn StoragePort, root: &Path) {
    let part = part_with(storage, &target(root, "unfinished.iso"), b"PART").await;
    let cases = [
        ("unfinished.iso", StorageErrorKind::NotFound),
        ("never-there.iso", StorageErrorKind::NotFound),
        ("seeded/disc", StorageErrorKind::IsFolder),
        ("seeded/../seeded/disc/one.iso", StorageErrorKind::NotFound),
        ("seeded//disc/one.iso", StorageErrorKind::NotFound),
        ("./seeded/disc/one.iso", StorageErrorKind::NotFound),
        ("", StorageErrorKind::NotFound),
    ];
    for (placed, kind) in cases {
        let opened = storage.open_finished(root, placed).await;
        assert_eq!(
            opened.map(drop).map_err(|error| error.kind),
            Err(kind),
            "{placed:?} opened as a finished file"
        );
    }
    storage.discard(part).await.expect("discard");
}
