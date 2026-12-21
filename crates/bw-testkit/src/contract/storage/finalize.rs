//! `finalize` follows the conflict policy.

use std::path::Path;

use bw_core::path::{ConflictPolicy, numbered};
use bw_core::ports::{StorageErrorKind, StoragePort};

use super::{part_with, target};

pub(super) async fn run(storage: &dyn StoragePort, root: &Path) {
    finalize_uses_a_free_target_as_is(storage, root).await;
    finalize_follows_the_conflict_policy(storage, root).await;
}

const POLICIES: [ConflictPolicy; 4] = [
    ConflictPolicy::Rename,
    ConflictPolicy::Overwrite,
    ConflictPolicy::Skip,
    ConflictPolicy::Fail,
];

async fn finalize_uses_a_free_target_as_is(storage: &dyn StoragePort, root: &Path) {
    for policy in POLICIES {
        let target = target(root, &format!("free-{policy:?}.iso"));
        let part = part_with(storage, &target, b"free").await;

        let finalized = storage.finalize(part, policy).await.expect("finalize");

        assert_eq!(
            finalized.as_path(),
            target.as_path(),
            "a free target was not used as is under {policy:?}"
        );
    }
}

async fn finalize_follows_the_conflict_policy(storage: &dyn StoragePort, root: &Path) {
    let target = target(root, "taken.iso");
    let first = part_with(storage, &target, b"first").await;
    storage
        .finalize(first, ConflictPolicy::Fail)
        .await
        .expect("first finalize");

    for policy in [ConflictPolicy::Fail, ConflictPolicy::Skip] {
        let refused = part_with(storage, &target, b"refused").await;
        let error = storage
            .finalize(refused, policy)
            .await
            .expect_err("a taken target must be refused");
        assert_eq!(error.kind, StorageErrorKind::AlreadyExists, "under {policy:?}");
    }

    for n in 1..=2 {
        let renamed = part_with(storage, &target, b"renamed").await;
        let renamed = storage
            .finalize(renamed, ConflictPolicy::Rename)
            .await
            .expect("rename");
        assert_eq!(
            renamed.as_path(),
            numbered(target.as_path(), n),
            "Rename did not take the first free numbered name"
        );
    }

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
