//! The storage contract with each mover forced.

use crate::FsStorage;
use crate::noreplace::Mover;

async fn meets_the_contract(mover: Mover) {
    let dir = tempfile::tempdir().expect("temp dir");
    let trash = tempfile::tempdir().expect("temp dir");
    let storage = FsStorage::new()
        .with_trash_folder(trash.path().to_owned())
        .with_mover(mover);

    bw_testkit::contract::storage::run(&storage, dir.path()).await;
}

#[tokio::test]
async fn the_native_rename_meets_the_contract() {
    meets_the_contract(Mover::Native).await;
}

#[tokio::test]
async fn hard_links_meet_the_contract() {
    meets_the_contract(Mover::Linked).await;
}

#[tokio::test]
async fn claims_meet_the_contract() {
    meets_the_contract(Mover::Claimed).await;
}
