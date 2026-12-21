mod support;

use bw_core::api::ErrorKind;
use bw_testkit::fakes::MemoryStorage;
use serde_json::json;
use support::{Peer, folder};

const GIB: u64 = 1 << 30;

#[tokio::test(start_paused = true)]
async fn free_space_names_the_volume_of_the_default_folder() {
    let storage = MemoryStorage::default().with_free_space(folder(), "Backup", 3 * GIB);
    let mut peer = Peer::ready_on(storage).await;

    let space = peer.ok("fs.freeSpace", json!({})).await;

    assert_eq!(space, json!({ "volume": "Backup", "freeBytes": 3 * GIB }));
}

#[tokio::test(start_paused = true)]
async fn free_space_follows_the_folder_a_download_would_use() {
    let elsewhere = folder().join("elsewhere");
    let storage = MemoryStorage::default()
        .with_free_space(folder(), "Backup", 3 * GIB)
        .with_free_space(&elsewhere, "Archive", 7);
    let mut peer = Peer::ready_on(storage).await;

    let space = peer.ok("fs.freeSpace", json!({ "directory": elsewhere })).await;

    assert_eq!(space, json!({ "volume": "Archive", "freeBytes": 7 }));
}

#[tokio::test(start_paused = true)]
async fn free_space_of_a_folder_to_be_made_is_the_nearest_folder_above_it() {
    let storage = MemoryStorage::default().with_free_space(folder(), "Backup", 3 * GIB);
    let mut peer = Peer::ready_on(storage).await;
    let missing = folder().join("not").join("yet");

    let space = peer.ok("fs.freeSpace", json!({ "directory": missing })).await;

    assert_eq!(space, json!({ "volume": "Backup", "freeBytes": 3 * GIB }));
}

#[tokio::test(start_paused = true)]
async fn free_space_with_no_folder_above_that_exists_is_a_storage_error() {
    let mut peer = Peer::ready_on(MemoryStorage::default()).await;
    let missing = folder().join("missing");

    let refused = peer.call("fs.freeSpace", json!({ "directory": missing })).await;

    let error = refused.error.expect("an error");
    assert_eq!(error.kind(), Some(ErrorKind::Storage));
    assert_eq!(error.data["storage"], "not_found");
    let reason = format!("free_space failed for {}: NotFound", missing.display());
    assert_eq!(error.message, reason, "the kind is in the data, not the message");
}

#[tokio::test(start_paused = true)]
async fn free_space_wants_a_full_folder_path() {
    let mut peer = Peer::ready().await;

    let refused = peer
        .call("fs.freeSpace", json!({ "directory": "relative/folder" }))
        .await;

    let kind = refused.error.as_ref().and_then(|error| error.kind());
    assert_eq!(kind, Some(ErrorKind::InvalidInput));
}
