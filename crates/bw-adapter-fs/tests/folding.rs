//! How a real volume compares names: the answer matches what the volume
//! does with a file whose name is given in another case or form, on the
//! volume that holds the temporary folder.

use bw_adapter_fs::FsStorage;
use bw_core::ports::StoragePort;

#[tokio::test]
async fn the_folding_matches_how_the_volume_finds_names() {
    let dir = tempfile::tempdir().expect("temp dir");
    std::fs::write(dir.path().join("probe café.txt"), b"x").expect("file");
    let other_case = dir.path().join("PROBE CAFÉ.TXT");
    let decomposed = dir.path().join("probe cafe\u{301}.txt");

    let folding = FsStorage::new()
        .name_folding(&dir.path().join("not made yet"))
        .await
        .expect("folding");

    assert_eq!(folding.is_case_insensitive, other_case.exists());
    assert_eq!(folding.is_normalization_insensitive, decomposed.exists());
}
