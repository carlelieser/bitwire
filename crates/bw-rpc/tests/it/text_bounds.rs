//! How long a job's link and folder may be (ARCHITECTURE §9.2): longer is
//! refused at its place in the params before anything is stored, by every
//! call that sets one; and a job stored before the bounds is still listed,
//! its long text cut and named in `truncated`.

use std::sync::Arc;

use bw_core::api::{ErrorKind, Response};
use bw_core::checksum::MAX_DIGEST_BYTES;
use bw_core::filename::MAX_NAME_BYTES;
use bw_core::ids::JobId;
use bw_core::ports::{StatePort, StateWrite};
use bw_core::text_bounds::{MAX_DIRECTORY_BYTES, MAX_HOST_BYTES, MAX_INPUT_BYTES};
use bw_testkit::fakes::{MemoryState, MemoryStorage};
use serde_json::{Value, json};

use crate::support::{self, Peer, Setup, URL};

/// A link of `len` bytes, its padding in the query.
fn link(len: usize) -> String {
    let base = "https://example.com/file.bin?sig=";
    format!("{base}{}", "s".repeat(len - base.len()))
}

/// An absolute folder of `len` bytes.
fn long_folder(len: usize) -> String {
    let root = support::folder().display().to_string();
    let separator = std::path::MAIN_SEPARATOR;
    format!("{root}{separator}{}", "d".repeat(len - root.len() - 1))
}

async fn job_count(peer: &mut Peer) -> Value {
    peer.ok("job.counts", json!({})).await["all"].clone()
}

/// A refusal of a text longer than its bound: of which field, where, and
/// how long it was against how long it may be.
struct Refusal {
    field: &'static str,
    path: &'static str,
    bytes: usize,
    max_bytes: usize,
}

const LINK: Refusal = Refusal {
    field: "input",
    path: "input",
    bytes: MAX_INPUT_BYTES + 1,
    max_bytes: MAX_INPUT_BYTES,
};
const FOLDER: Refusal = Refusal {
    field: "directory",
    path: "directory",
    bytes: MAX_DIRECTORY_BYTES + 1,
    max_bytes: MAX_DIRECTORY_BYTES,
};

impl Refusal {
    const fn at(self, path: &'static str) -> Self {
        Self { path, ..self }
    }

    fn assert_refused(&self, response: Response) {
        let error = response.error.expect("refused");
        assert_eq!(error.code, ErrorKind::InvalidInput.code());
        assert_eq!(error.data["field"], self.field);
        assert_eq!(error.data["path"], self.path);
        assert_eq!(
            error.data["size"],
            json!({ "bytes": self.bytes, "maxBytes": self.max_bytes })
        );
        assert!(
            error.message.len() < 100,
            "the message quotes the text: {}",
            error.message.len()
        );
    }
}

#[tokio::test(start_paused = true)]
async fn a_link_longer_than_a_jobs_may_be_is_refused_at_its_row_and_nothing_is_added() {
    let mut peer = Peer::ready().await;
    let long = link(MAX_INPUT_BYTES + 1);

    let bare = peer.call("job.add", json!({ "inputs": [URL, long] })).await;
    let entry = peer
        .call("job.add", json!({ "inputs": [URL, { "input": long }] }))
        .await;

    LINK.at("inputs[1]").assert_refused(bare);
    LINK.at("inputs[1].input").assert_refused(entry);
    assert_eq!(job_count(&mut peer).await, json!(0));
}

#[tokio::test(start_paused = true)]
async fn a_link_of_the_bound_exactly_is_added_whole() {
    let mut peer = Peer::ready().await;
    let longest = link(MAX_INPUT_BYTES);

    let added = peer.ok("job.add", json!({ "inputs": [longest] })).await;

    assert_eq!(added["jobs"][0]["input"], json!(longest));
    assert!(added["jobs"][0].get("truncated").is_none());
}

#[tokio::test(start_paused = true)]
async fn every_call_that_takes_a_link_refuses_one_too_long_where_it_is() {
    let mut peer = Peer::ready().await;
    let id = peer.ok("job.add", json!({ "inputs": [URL] })).await["ids"][0].clone();
    let long = link(MAX_INPUT_BYTES + 1);

    let refreshed = peer
        .call("job.refreshSource", json!({ "id": id, "input": long }))
        .await;
    let probed = peer.call("job.probe", json!({ "input": long })).await;
    let checked = peer
        .call("job.checkDuplicates", json!({ "inputs": [URL, long] }))
        .await;
    let previewed = peer
        .call("job.previewNames", json!({ "inputs": [{ "input": long }] }))
        .await;

    LINK.assert_refused(refreshed);
    LINK.assert_refused(probed);
    LINK.at("inputs[1]").assert_refused(checked);
    LINK.at("inputs[0].input").assert_refused(previewed);
}

#[tokio::test(start_paused = true)]
async fn every_call_that_takes_a_folder_refuses_one_too_long_where_it_is() {
    let mut peer = Peer::ready().await;
    let id = peer.ok("job.add", json!({ "inputs": [URL] })).await["ids"][0].clone();
    let long = long_folder(MAX_DIRECTORY_BYTES + 1);

    let added = peer
        .call(
            "job.add",
            json!({ "inputs": [URL], "onDuplicate": "add", "options": { "directory": long } }),
        )
        .await;
    let updated = peer
        .call("job.update", json!({ "id": id, "directory": long }))
        .await;
    let queue = peer
        .call(
            "queue.create",
            json!({ "name": "Long", "maxActive": 1, "directory": long }),
        )
        .await;
    let setting = peer
        .call("settings.patch", json!({ "storage.default_dir": long }))
        .await;

    FOLDER.at("options.directory").assert_refused(added);
    FOLDER.assert_refused(updated);
    FOLDER.assert_refused(queue);
    let setting = setting.error.expect("refused");
    assert_eq!(setting.code, ErrorKind::InvalidInput.code());
    assert_eq!(setting.message, "storage.default_dir may hold at most 32 KiB");
    assert_eq!(job_count(&mut peer).await, json!(1));
}

#[tokio::test(start_paused = true)]
async fn a_job_stored_before_the_bounds_is_listed_with_its_link_cut_and_marked() {
    let state = Arc::new(MemoryState::default());
    let setup = Setup {
        state: Arc::clone(&state),
        ..Setup::default()
    };
    let mut peer = Peer::ready_in(MemoryStorage::default(), setup).await;
    let id = peer.ok("job.add", json!({ "inputs": [URL] })).await["ids"][0].clone();
    let job_id: JobId = id.as_str().expect("an id").parse().expect("a job id");
    let mut stored = state.job(job_id).await.expect("read").expect("the job");
    let long = link(4 * MAX_INPUT_BYTES);
    stored.input = bw_core::locator::Locator::parse(&long).expect("a URL");
    state
        .commit(vec![StateWrite::put_job(stored)])
        .await
        .expect("stored");

    let listed = peer.ok("job.list", json!({ "limit": 10 })).await;
    let got = peer.ok("job.get", json!({ "id": id })).await;

    let view = &listed["jobs"][0];
    assert_eq!(view["truncated"], json!(["input"]));
    assert_eq!(view["input"], json!(long[..MAX_INPUT_BYTES]));
    assert_eq!(got["input"], view["input"]);
    assert_eq!(got["truncated"], json!(["input"]));
}

#[tokio::test(start_paused = true)]
async fn a_checksum_or_name_past_its_bound_is_refused_without_quoting_it() {
    let mut peer = Peer::ready().await;
    let longest = format!("xxh-128:{}", "ab".repeat(MAX_DIGEST_BYTES));
    let longer = format!("xxh-128:{}", "ab".repeat(MAX_DIGEST_BYTES + 1));
    let huge = format!("xxh-128:{}", "ab".repeat(MAX_INPUT_BYTES));
    let name = "n".repeat(MAX_NAME_BYTES + 1);

    let kept = peer
        .ok(
            "job.add",
            json!({ "inputs": [{ "input": URL, "checksum": longest }] }),
        )
        .await;
    let refused = [longer, huge].map(|checksum| json!({ "input": link(100), "checksum": checksum }));
    let refused = [
        peer.call("job.add", json!({ "inputs": [refused[0]] })).await,
        peer.call("job.add", json!({ "inputs": [refused[1]] })).await,
        peer.call(
            "job.add",
            json!({ "inputs": [{ "input": link(100), "name": name }] }),
        )
        .await,
    ];

    assert_eq!(
        kept["jobs"][0]["checksums"][0]["expected"].as_str().map(str::len),
        Some(2 * MAX_DIGEST_BYTES)
    );
    for response in refused {
        let error = response.error.expect("refused");
        assert_eq!(error.code, ErrorKind::InvalidInput.code());
        assert!(error.message.len() < 400, "{} bytes", error.message.len());
    }
    assert_eq!(job_count(&mut peer).await, json!(1));
}

#[tokio::test(start_paused = true)]
async fn an_add_whose_sorted_folder_would_pass_the_bound_is_refused_at_its_row() {
    let default = long_folder(MAX_DIRECTORY_BYTES - 4);
    let mut peer = Peer::ready_on(MemoryStorage::default().with_folder(&default)).await;
    let sorted = json!({ "storage.default_dir": default, "storage.sort_by_category": true });
    peer.ok("settings.patch", sorted).await;
    let archive = "https://example.com/files/a.zip";

    let sorted = peer.call("job.add", json!({ "inputs": [archive] })).await;
    let chosen = peer
        .call(
            "job.add",
            json!({ "inputs": [archive], "options": { "directory": default } }),
        )
        .await;

    // Category sorting puts an archive in the default folder's `Archives`.
    let refusal = Refusal {
        path: "inputs[0]",
        bytes: default.len() + 1 + "Archives".len(),
        ..FOLDER
    };
    refusal.assert_refused(sorted);
    assert!(chosen.error.is_none(), "{chosen:?}");
    assert_eq!(job_count(&mut peer).await, json!(1));
}

#[tokio::test(start_paused = true)]
async fn a_link_whose_host_no_name_can_be_is_refused_where_it_is_given() {
    let mut peer = Peer::ready().await;
    let host = vec!["a".repeat(63); 5].join(".");
    let link = format!("https://{host}/file.bin");

    let added = peer.call("job.add", json!({ "inputs": [URL, link] })).await;
    let probed = peer.call("job.probe", json!({ "input": link })).await;

    let refusal = Refusal {
        field: "host",
        path: "inputs[1]",
        bytes: host.len(),
        max_bytes: MAX_HOST_BYTES,
    };
    refusal.assert_refused(added);
    Refusal {
        path: "input",
        ..refusal
    }
    .assert_refused(probed);
    assert_eq!(job_count(&mut peer).await, json!(0));
}
