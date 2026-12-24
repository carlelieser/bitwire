//! `create_part`: a part is created with its first bytes only where there
//! is none, and one already there is left as it was.

use std::path::Path;

use bw_core::ports::{Beneath, Preallocate, StorageErrorKind, StoragePort};
use bytes::Bytes;

use super::target;

pub(super) async fn run(storage: &dyn StoragePort, root: &Path) {
    a_created_part_holds_its_head_and_reopens_with_it(storage, root).await;
    a_part_already_there_is_not_created_again(storage, root).await;
}

async fn a_created_part_holds_its_head_and_reopens_with_it(storage: &dyn StoragePort, root: &Path) {
    let target = target(root, "created.parts");
    let part = storage
        .create_part(&Beneath::new(root, "created.parts"), Bytes::from_static(b"HEAD"))
        .await
        .expect("create_part");
    assert_eq!(storage.size(&part).await.expect("size"), 4);
    storage.close(part).await.expect("close");

    let part = storage
        .prepare(&target, None, Preallocate::None)
        .await
        .expect("prepare");
    let head = storage.read_at(&part, 0..4).await.expect("read_at");
    assert_eq!(&head[..], b"HEAD", "the head did not reach the part");
    storage.discard(part).await.expect("discard");
}

async fn a_part_already_there_is_not_created_again(storage: &dyn StoragePort, root: &Path) {
    let target = target(root, "existing.parts");
    let part = super::part_with(storage, &target, b"OLD BYTES").await;
    storage.close(part).await.expect("close");

    let file = Beneath::new(root, "existing.parts");
    let again = storage.create_part(&file, Bytes::from_static(b"NEW")).await;

    assert_eq!(
        again.err().map(|error| error.kind),
        Some(StorageErrorKind::AlreadyExists)
    );
    assert_eq!(storage.part_size(&target).await.expect("part_size"), Some(9));
    let part = storage
        .prepare(&target, None, Preallocate::None)
        .await
        .expect("prepare");
    storage.discard(part).await.expect("discard");
}
