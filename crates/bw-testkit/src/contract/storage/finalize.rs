//! `finalize` follows the conflict policy.

use std::path::Path;

use bw_core::path::ConflictPolicy;
use bw_core::ports::{StorageErrorKind, StoragePort};

use super::{part_with, target};

pub(super) async fn run(storage: &dyn StoragePort, root: &Path) {
    finalize_uses_a_free_target_as_is(storage, root).await;
    finalize_follows_the_conflict_policy(storage, root).await;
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
