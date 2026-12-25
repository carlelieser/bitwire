//! `StoragePort`: bytes written at any offset read back unchanged, finalize
//! follows the conflict policy, and discarded parts are gone.

use std::path::Path;

use bw_core::path::{ConflictPolicy, PartHandle, TargetPath};
use bw_core::ports::{Preallocate, StorageErrorKind, StoragePort};
use bytes::Bytes;

pub mod beneath;
mod create;
mod finalize;
mod finished;
mod folders;
mod trash;

/// Runs the suite with targets under `root`, an existing empty directory.
pub async fn run(storage: &dyn StoragePort, root: &Path) {
    out_of_order_writes_read_back(storage, root).await;
    a_part_s_size_is_the_end_of_its_furthest_write(storage, root).await;
    a_closed_part_reopens_with_its_bytes(storage, root).await;
    create::run(storage, root).await;
    finalize::run(storage, root).await;
    discarded_parts_are_unknown(storage, root).await;
    a_part_says_how_long_it_is(storage, root).await;
    a_closed_part_moves_with_its_bytes(storage, root).await;
    trash::run(storage, root).await;
    finished::run(storage, root).await;
    folders::run(storage, root).await;
    only_a_finished_file_takes_a_name(storage, root).await;
    only_an_existing_folder_passes_the_check(storage, root).await;
    only_a_folder_is_a_folder(storage, root).await;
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

async fn a_part_s_size_is_the_end_of_its_furthest_write(storage: &dyn StoragePort, root: &Path) {
    let target = target(root, "growing.bin");
    let part = storage.prepare(&target, None, Preallocate::None).await;
    let part = part.expect("prepare");
    assert_eq!(storage.size(&part).await.expect("size"), 0, "a new part");
    let tail = storage.write_at(&part, 8, Bytes::from_static(b"IJKL")).await;
    tail.expect("write tail");
    let head = storage.write_at(&part, 0, Bytes::from_static(b"AB")).await;
    head.expect("write head");
    assert_eq!(storage.size(&part).await.expect("size"), 12, "after the writes");
    storage.close(part).await.expect("close");
    let part = storage.prepare(&target, None, Preallocate::None).await;
    let part = part.expect("reopen");
    assert_eq!(storage.size(&part).await.expect("size"), 12, "reopened");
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

async fn a_part_says_how_long_it_is(storage: &dyn StoragePort, root: &Path) {
    let sized = target(root, "sized.iso");
    let size = async || storage.part_size(&sized).await.expect("part_size");
    assert_eq!(size().await, None, "no part yet");
    let part = part_with(storage, &sized, b"seven b").await;
    storage.close(part).await.expect("close");
    assert_eq!(size().await, Some(7));

    let part = storage
        .prepare(&sized, None, Preallocate::None)
        .await
        .expect("prepare");
    storage.discard(part).await.expect("discard");
    assert_eq!(size().await, None, "a discarded part is gone");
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

async fn only_a_folder_is_a_folder(storage: &dyn StoragePort, root: &Path) {
    let file = target(root, "plain.iso");
    let part = part_with(storage, &file, b"data").await;
    storage
        .finalize(part, ConflictPolicy::Fail)
        .await
        .expect("finalize");

    let folder = TargetPath::new(root.to_owned()).expect("contract root must be absolute");
    assert_eq!(storage.is_folder(&folder).await, Ok(true), "a folder was not one");
    assert_eq!(storage.is_folder(&file).await, Ok(false), "a file was a folder");
    let free = target(root, "nothing-here");
    assert_eq!(
        storage.is_folder(&free).await,
        Ok(false),
        "a free name was a folder"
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

    let file = target(root, "not-a-folder.iso");
    let part = part_with(storage, &file, b"data").await;
    storage
        .finalize(part, ConflictPolicy::Fail)
        .await
        .expect("finalize");
    let at_file = storage.check_folder(file.as_path()).await;
    assert_eq!(
        at_file.map_err(|error| error.kind),
        Err(StorageErrorKind::NotADirectory),
        "a file passed as a folder, or was told apart from a missing folder"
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
