//! `remove_dir_if_empty`: a folder goes only once nothing is in it, never
//! what is in it, and one already gone needs nothing (A-113).

use std::path::Path;

use bw_core::path::{ConflictPolicy, TargetPath};
use bw_core::ports::{Beneath, Preallocate, StorageErrorKind, StoragePort};
use bytes::Bytes;

pub async fn run(storage: &dyn StoragePort, root: &Path) {
    let file = Beneath::new(root, "emptied/inner/kept.bin");
    let part = storage.prepare_beneath(&file, Some(4), Preallocate::Auto).await;
    let part = part.expect("prepare_beneath");
    let written = storage.write_at(&part, 0, Bytes::from_static(b"KEPT")).await;
    written.expect("write_at");
    storage
        .finalize(part, ConflictPolicy::Fail)
        .await
        .expect("finalize");
    let (inner, outer) = (root.join("emptied/inner"), root.join("emptied"));

    for folder in [&inner, &outer] {
        let refused = storage
            .remove_dir_if_empty(folder)
            .await
            .map_err(|error| error.kind);
        assert_eq!(
            refused,
            Err(StorageErrorKind::NotEmpty),
            "{} was not empty",
            folder.display()
        );
    }
    let kept = TargetPath::new(inner.join("kept.bin")).expect("absolute");
    assert_eq!(storage.exists(&kept).await, Ok(true), "a file in it stays");

    storage.trash(&kept).await.expect("trash");
    for folder in [&inner, &outer, &outer] {
        let removed = storage.remove_dir_if_empty(folder).await;
        assert_eq!(removed, Ok(()), "{} was empty, or gone", folder.display());
    }
    let outer = TargetPath::new(outer).expect("absolute");
    assert_eq!(
        storage.is_folder(&outer).await,
        Ok(false),
        "the emptied folder is gone"
    );
}
