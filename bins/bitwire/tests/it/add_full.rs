use std::sync::Arc;

use bw_core::api::{ErrorData, ErrorKind, Request, RpcError};
use bw_core::ports::StorageErrorKind;

use crate::support::changing::jobs;
use crate::support::library::Held;

const LINK: &str = "https://example.com/big.iso";

fn full(volume: Option<&str>, reason: &str) -> RpcError {
    let mut data = ErrorData::of(ErrorKind::Storage);
    data.storage = Some(StorageErrorKind::NoSpace);
    data.volume = volume.map(str::to_owned);
    RpcError::with_data(data, reason)
}

async fn refused(refusal: RpcError) -> crate::support::Ran {
    let first =
        Arc::new(move |request: &Request| (request.method == "job.add").then(|| Err(refusal.clone())));
    let held = Held::answering(jobs(), 100, first);
    held.bitwire(&["add", LINK]).await
}

#[tokio::test]
async fn an_add_the_data_folder_has_no_room_for_names_the_volume_and_says_to_free_space() {
    let reason = "Macintosh HD, where Bitwire keeps its data, is full";

    let ran = refused(full(Some("Macintosh HD"), reason)).await;

    assert_eq!((ran.code, ran.out.as_str()), (1, ""), "{ran:?}");
    assert_eq!(
        ran.err,
        format!("error: {reason}\nhint: free some space on it, then try again.\n")
    );
}

#[tokio::test]
async fn an_add_the_data_folder_has_no_room_for_on_an_unknown_volume_says_the_same() {
    let reason = "the disk where Bitwire keeps its data is full";

    let ran = refused(full(None, reason)).await;

    assert_eq!(ran.code, 1, "{ran:?}");
    assert_eq!(
        ran.err,
        format!("error: {reason}\nhint: free some space on it, then try again.\n")
    );
}
