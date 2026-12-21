//! `StoragePort`: bytes written at any offset read back unchanged, finalize
//! follows the conflict policy, and discarded parts are gone.

use std::path::Path;

use bw_core::path::{ConflictPolicy, PartHandle, TargetPath};
use bw_core::ports::{Preallocate, StorageErrorKind, StoragePort};
use bytes::Bytes;

/// Runs the suite with targets under `root`, an existing empty directory.
pub async fn run(storage: &dyn StoragePort, root: &Path) {
    out_of_order_writes_read_back(storage, root).await;
    a_closed_part_reopens_with_its_bytes(storage, root).await;
    finalize_uses_a_free_target_as_is(storage, root).await;
    finalize_follows_the_conflict_policy(storage, root).await;
    discarded_parts_are_unknown(storage, root).await;
    a_closed_part_moves_with_its_bytes(storage, root).await;
    a_trashed_file_leaves_its_folder(storage, root).await;
    only_a_finished_file_takes_a_name(storage, root).await;
    only_an_existing_folder_passes_the_check(storage, root).await;
    a_folder_reports_the_space_its_volume_has_left(storage, root).await;
}

fn target(root: &Path, name: &str) -> TargetPath {
    TargetPath::new(root.join(name)).expect("contract root must be absolute")
}

async fn part_with(storage: &dyn StoragePort, target: &TargetPath, data: &'static [u8]) -> PartHandle {
    let part = storage
        .prepare(target, Some(data.len() as u64), Preallocate::Auto)
        .await
        .expect("prepare");
    storage
        .write_at(&part, 0, Bytes::from_static(data))
        .await
        .expect("write_at");
    storage.flush(&part).await.expect("flush");
    part
}

async fn out_of_order_writes_read_back(storage: &dyn StoragePort, root: &Path) {
    let target = target(root, "segments.bin");
    let part = storage
        .prepare(&target, Some(12), Preallocate::Auto)
        .await
        .expect("prepare");
    storage
        .write_at(&part, 8, Bytes::from_static(b"IJKL"))
        .await
        .expect("write tail");
    storage
        .write_at(&part, 0, Bytes::from_static(b"ABCD"))
        .await
        .expect("write head");
    storage
        .write_at(&part, 4, Bytes::from_static(b"EFGH"))
        .await
        .expect("write middle");
    storage.flush(&part).await.expect("flush");

    let middle = storage.read_at(&part, 2..10).await.expect("read_at");
    assert_eq!(
        &middle[..],
        b"CDEFGHIJ",
        "read_at returned other bytes than were written"
    );
    storage.discard(part).await.expect("discard");
}

async fn a_closed_part_reopens_with_its_bytes(storage: &dyn StoragePort, root: &Path) {
    let target = target(root, "paused.bin");
    let part = part_with(storage, &target, b"KEEP").await;
    storage.close(part).await.expect("close");

    let reopened = storage
        .prepare(&target, Some(4), Preallocate::Auto)
        .await
        .expect("reopen");
    let kept = storage.read_at(&reopened, 0..4).await.expect("read_at");

    assert_eq!(&kept[..], b"KEEP", "a reopened part lost its bytes");
    storage.discard(reopened).await.expect("discard");
}

async fn finalize_uses_a_free_target_as_is(storage: &dyn StoragePort, root: &Path) {
    let target = target(root, "free.iso");
    let part = part_with(storage, &target, b"free").await;

    let finalized = storage
        .finalize(part, ConflictPolicy::Rename)
        .await
        .expect("finalize");

    assert_eq!(
        finalized.as_path(),
        target.as_path(),
        "a free target was not used as is"
    );
}

async fn finalize_follows_the_conflict_policy(storage: &dyn StoragePort, root: &Path) {
    let target = target(root, "taken.iso");
    let first = part_with(storage, &target, b"first").await;
    storage
        .finalize(first, ConflictPolicy::Fail)
        .await
        .expect("first finalize");

    let refused = part_with(storage, &target, b"refused").await;
    let error = storage
        .finalize(refused, ConflictPolicy::Fail)
        .await
        .expect_err("Fail must refuse a taken target");
    assert_eq!(error.kind, StorageErrorKind::AlreadyExists);

    let renamed = part_with(storage, &target, b"renamed").await;
    let renamed = storage
        .finalize(renamed, ConflictPolicy::Rename)
        .await
        .expect("rename");
    assert_ne!(
        renamed.as_path(),
        target.as_path(),
        "Rename reused a taken target"
    );
    assert_eq!(
        renamed.as_path().parent(),
        target.as_path().parent(),
        "Rename moved to another folder"
    );

    let replaced = part_with(storage, &target, b"replaced").await;
    let replaced = storage
        .finalize(replaced, ConflictPolicy::Overwrite)
        .await
        .expect("overwrite");
    assert_eq!(
        replaced.as_path(),
        target.as_path(),
        "Overwrite did not use the target"
    );
}

async fn discarded_parts_are_unknown(storage: &dyn StoragePort, root: &Path) {
    let part = part_with(storage, &target(root, "gone.iso"), b"gone").await;
    let handle = part;
    storage.discard(part).await.expect("discard");

    let error = storage
        .write_at(&handle, 0, Bytes::from_static(b"x"))
        .await
        .expect_err("write to discarded part");
    assert_eq!(error.kind, StorageErrorKind::UnknownPart);
}

async fn a_closed_part_moves_with_its_bytes(storage: &dyn StoragePort, root: &Path) {
    let from = target(root, "before.bin");
    let to = target(root, "moved/after.bin");
    let part = part_with(storage, &from, b"partial").await;
    let open = storage.relocate(&from, &to).await.map_err(|error| error.kind);
    assert_eq!(open, Err(StorageErrorKind::AlreadyExists), "an open part moved");
    storage.close(part).await.expect("close");

    storage.relocate(&from, &to).await.expect("relocate");

    let moved = storage
        .prepare(&to, Some(7), Preallocate::Auto)
        .await
        .expect("prepare");
    let bytes = storage.read_at(&moved, 0..7).await.expect("read_at");
    assert_eq!(&bytes[..], b"partial", "the moved part lost its bytes");
    storage.close(moved).await.expect("close");
    let other = part_with(storage, &from, b"other").await;
    storage.close(other).await.expect("close");
    let taken = storage.relocate(&from, &to).await.map_err(|error| error.kind);
    assert_eq!(
        taken,
        Err(StorageErrorKind::AlreadyExists),
        "a part replaced another"
    );
    let nothing = storage
        .relocate(&target(root, "never.bin"), &target(root, "elsewhere.bin"))
        .await;
    assert_eq!(nothing, Ok(()), "a job with no part could not move");
}

async fn a_trashed_file_leaves_its_folder(storage: &dyn StoragePort, root: &Path) {
    let target = target(root, "unwanted.iso");
    let part = part_with(storage, &target, b"first").await;
    storage
        .finalize(part, ConflictPolicy::Fail)
        .await
        .expect("finalize");

    storage.trash(&target).await.expect("trash");

    let again = storage.trash(&target).await.map_err(|error| error.kind);
    assert_eq!(
        again,
        Err(StorageErrorKind::NotFound),
        "the trashed file was still there"
    );
    let part = part_with(storage, &target, b"second").await;
    let placed = storage.finalize(part, ConflictPolicy::Fail).await;
    assert!(placed.is_ok(), "a trashed file still held its name");
}

async fn only_a_finished_file_takes_a_name(storage: &dyn StoragePort, root: &Path) {
    let target = target(root, "named.iso");
    assert_eq!(storage.exists(&target).await, Ok(false), "a free name was taken");
    let part = part_with(storage, &target, b"partial").await;
    assert_eq!(storage.exists(&target).await, Ok(false), "a part took the name");

    storage
        .finalize(part, ConflictPolicy::Fail)
        .await
        .expect("finalize");

    assert_eq!(
        storage.exists(&target).await,
        Ok(true),
        "a file did not take the name"
    );
}

async fn only_an_existing_folder_passes_the_check(storage: &dyn StoragePort, root: &Path) {
    let existing = storage.check_folder(root).await;
    assert_eq!(existing, Ok(()), "an existing folder was refused");

    let missing = storage.check_folder(&root.join("no-such-folder")).await;
    assert_eq!(
        missing.map_err(|error| error.kind),
        Err(StorageErrorKind::NotFound),
        "a missing folder passed"
    );
}

async fn a_folder_reports_the_space_its_volume_has_left(storage: &dyn StoragePort, root: &Path) {
    let space = storage.free_space(root).await.expect("free space of the root");
    assert!(space.available_bytes > 0, "an empty volume was reported");
    assert!(!space.volume.is_empty(), "the volume had no name");

    let missing = storage.free_space(&root.join("no-such-folder")).await;
    assert_eq!(
        missing.map_err(|error| error.kind),
        Err(StorageErrorKind::NotFound),
        "a missing folder had free space"
    );
}
