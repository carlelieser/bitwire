//! A row whose file path would pass a job's folder bound (P-40): one that
//! category sorting would put too deep is added in the folder it has
//! without its category's, and says so; one whose own folder and name are
//! too long together is refused at its row, and `job.previewNames` names
//! that refusal for the row instead of refusing the call.

use bw_core::api::{ErrorKind, Response};
use bw_core::text_bounds::MAX_DIRECTORY_BYTES;
use bw_testkit::fakes::MemoryStorage;
use serde_json::{Value, json};

use crate::support::Peer;
use crate::text_bounds::long_folder;

const ARCHIVE: &str = "https://example.com/files/a.zip";

/// A peer whose default folder is `len` bytes, with category sorting on.
async fn sorting_into(default: &str) -> Peer {
    let mut peer = Peer::ready_on(MemoryStorage::default().with_folder(default)).await;
    let sorted = json!({ "storage.default_dir": default, "storage.sort_by_category": true });
    peer.ok("settings.patch", sorted).await;
    peer
}

/// The too-long refusal of the row at `inputs[0]`, as `bytes` long.
fn assert_row_refused(error: &Value, bytes: usize) {
    assert_eq!(error["code"], json!(ErrorKind::InvalidInput.code()), "{error}");
    assert_eq!(error["data"]["path"], json!("inputs[0]"), "{error}");
    assert_eq!(error["data"]["field"], json!("directory"), "{error}");
    let size = json!({ "bytes": bytes, "maxBytes": MAX_DIRECTORY_BYTES });
    assert_eq!(error["data"]["size"], size, "{error}");
}

fn error_of(response: Response) -> Value {
    serde_json::to_value(response.error.expect("refused")).expect("error")
}

#[tokio::test(start_paused = true)]
async fn a_row_whose_category_folder_would_pass_the_bound_is_added_in_the_default_folder_and_says_so() {
    // `Archives` makes the category folder 2 bytes past the bound, while
    // the default folder holds `a.zip` within it.
    let default = long_folder(MAX_DIRECTORY_BYTES - "/a.zip".len() + 1 - 2);
    let mut peer = sorting_into(&default).await;
    let kept = json!({ "reason": "tooLong", "category": "archives" });

    let preview = peer
        .ok("job.previewNames", json!({ "inputs": [{ "input": ARCHIVE }] }))
        .await;
    let added = peer.ok("job.add", json!({ "inputs": [ARCHIVE] })).await;

    let row = &preview["names"][0];
    assert_eq!(row["folderKept"], kept, "{row}");
    assert!(row.get("error").is_none(), "{row}");
    assert_eq!(added["jobs"][0]["directory"], json!(default));
    assert_eq!(added["jobs"][0]["folderKept"], kept);
}

#[tokio::test(start_paused = true)]
async fn a_row_whose_folder_and_name_would_pass_the_bound_is_refused_at_its_row_and_named_at_preview() {
    let folder = long_folder(MAX_DIRECTORY_BYTES - 4);
    let mut peer = Peer::ready_on(MemoryStorage::default().with_folder(&folder)).await;
    let options = json!({ "directory": folder });
    let bytes = folder.len() + "/a.zip".len();

    let preview = peer
        .ok(
            "job.previewNames",
            json!({ "inputs": [{ "input": ARCHIVE }], "options": options }),
        )
        .await;
    let added = peer
        .call("job.add", json!({ "inputs": [ARCHIVE], "options": options }))
        .await;

    let row = &preview["names"][0];
    assert_eq!(row["kind"], json!("refused"), "{row}");
    assert!(row.get("folderKept").is_none(), "{row}");
    assert_row_refused(&row["error"], bytes);
    assert_row_refused(&error_of(added), bytes);
    assert_eq!(peer.ok("job.counts", json!({})).await["all"], json!(0));
}

#[tokio::test(start_paused = true)]
async fn a_shared_folder_past_the_bound_is_named_for_every_row_at_preview_and_refuses_the_add() {
    let folder = long_folder(MAX_DIRECTORY_BYTES + 1);
    let mut peer = Peer::ready().await;
    let params =
        json!({ "inputs": [{ "input": ARCHIVE }, { "input": ARCHIVE }], "options": { "directory": folder } });

    let preview = peer.ok("job.previewNames", params.clone()).await;
    let added = error_of(
        peer.call(
            "job.add",
            json!({ "inputs": [ARCHIVE], "options": { "directory": folder } }),
        )
        .await,
    );

    for row in preview["names"].as_array().expect("rows") {
        assert_eq!(row["kind"], json!("refused"), "{row}");
        assert_eq!(row["error"]["data"], added["data"], "{row}");
    }
    assert_eq!(added["data"]["path"], json!("options.directory"));
}
