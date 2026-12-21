//! `trash` takes a finished file away, and `restore` gives it back without
//! replacing a file that took its name meanwhile.

use std::path::Path;

use bw_core::path::{ConflictPolicy, TargetPath};
use bw_core::ports::{StorageErrorKind, StoragePort, Trashed};

use super::{part_with, target};

pub(super) async fn run(storage: &dyn StoragePort, root: &Path) {
    a_trashed_file_leaves_its_folder(storage, root).await;
    a_trashed_file_comes_back_to_its_name(storage, root).await;
    a_file_comes_back_only_to_a_free_name(storage, root).await;
    only_what_the_trash_holds_comes_back(storage, root).await;
}

async fn finished(storage: &dyn StoragePort, root: &Path, name: &str, data: &'static [u8]) -> TargetPath {
    let target = target(root, name);
    let part = part_with(storage, &target, data).await;
    storage
        .finalize(part, ConflictPolicy::Fail)
        .await
        .expect("finalize");
    target
}

/// What `restore` takes for the trashed file; `None` from a Trash that
/// gives nothing back, which leaves nothing more to check.
async fn trashed(storage: &dyn StoragePort, target: &TargetPath) -> Option<String> {
    match storage.trash(target).await.expect("trash") {
        Trashed::Restorable(trashed) => Some(trashed),
        Trashed::Final => None,
    }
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

async fn a_trashed_file_comes_back_to_its_name(storage: &dyn StoragePort, root: &Path) {
    let target = finished(storage, root, "wanted.iso", b"kept").await;
    let Some(trashed) = trashed(storage, &target).await else {
        return;
    };

    storage.restore(&trashed, &target).await.expect("restore");

    assert_eq!(
        storage.exists(&target).await,
        Ok(true),
        "the file did not come back"
    );
}

async fn a_file_comes_back_only_to_a_free_name(storage: &dyn StoragePort, root: &Path) {
    let target = finished(storage, root, "renewed.iso", b"old").await;
    let Some(old) = trashed(storage, &target).await else {
        return;
    };
    finished(storage, root, "renewed.iso", b"new").await;

    let refused = storage.restore(&old, &target).await.map_err(|error| error.kind);

    assert_eq!(
        refused,
        Err(StorageErrorKind::AlreadyExists),
        "a restore replaced the file that took the name"
    );
    trashed(storage, &target).await;
    let kept = storage.restore(&old, &target).await;
    assert_eq!(kept, Ok(()), "the refused file did not stay in the Trash");
}

async fn only_what_the_trash_holds_comes_back(storage: &dyn StoragePort, root: &Path) {
    let target = target(root, "never-trashed.iso");
    let never = root.join("never-trashed").to_string_lossy().into_owned();

    let restored = storage.restore(&never, &target).await.map_err(|error| error.kind);

    assert_eq!(restored, Err(StorageErrorKind::NotFound));
}
