use crate::support::{Peer, URL};
use serde_json::json;

const MAGNET: &str = "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567";
const OTHER: &str = "https://example.com/other.bin";

#[tokio::test(start_paused = true)]
async fn each_row_is_fresh_a_jobs_link_or_a_repeat_and_nothing_is_added() {
    let mut peer = Peer::ready().await;
    let held = peer
        .ok("queue.create", json!({ "name": "Held", "maxActive": 1 }))
        .await;
    peer.ok("queue.pause", json!({ "id": held["id"] })).await;
    let options = json!({ "queue": held["id"] });
    let added = peer
        .ok("job.add", json!({ "inputs": [URL], "options": options }))
        .await;
    let job = &added["jobs"][0];
    peer.ok("job.pause", json!({ "ids": [job["id"]] })).await;
    let with_login = URL.replacen("https://", "https://user:secret@", 1);

    let found = peer
        .ok(
            "job.checkDuplicates",
            json!({ "inputs": [OTHER, URL, with_login, OTHER, "https://EXAMPLE.com:443/other.bin"] }),
        )
        .await;

    assert_eq!(
        found["duplicates"],
        json!([
            { "kind": "fresh" },
            { "kind": "existing", "job": job["id"], "state": "paused" },
            { "kind": "repeat", "of": 1 },
            { "kind": "repeat", "of": 0 },
            { "kind": "repeat", "of": 0 },
        ])
    );
    assert_eq!(
        peer.ok("job.list", json!({})).await["jobs"]
            .as_array()
            .map(Vec::len),
        Some(1)
    );
}

#[tokio::test(start_paused = true)]
async fn rows_are_required_and_bounded() {
    let mut peer = Peer::ready().await;
    let rows = |count: usize| (0..count).map(|row| format!("{OTHER}?{row}")).collect::<Vec<_>>();

    let none = peer.call("job.checkDuplicates", json!({ "inputs": [] })).await;
    let most = peer
        .call("job.checkDuplicates", json!({ "inputs": rows(500) }))
        .await;
    let too_many = peer
        .call("job.checkDuplicates", json!({ "inputs": rows(501) }))
        .await;

    assert_eq!(none.error.expect("refused").code, -32602);
    assert!(most.error.is_none(), "{:?}", most.error);
    let error = too_many.error.expect("refused");
    assert_eq!(error.code, -32602);
    assert_eq!(error.data, json!({ "kind": "invalid_params", "maxRows": 500 }));
}

#[tokio::test(start_paused = true)]
async fn an_input_job_add_refuses_answers_invalid_in_its_place() {
    let mut peer = Peer::ready().await;

    let result = peer
        .call(
            "job.checkDuplicates",
            json!({ "inputs": [URL, MAGNET, "not a url"] }),
        )
        .await;
    assert!(result.error.is_none(), "{:?}", result.error);
    let duplicates = result.result.expect("answered")["duplicates"]
        .as_array()
        .expect("duplicates answered")
        .clone();
    assert_eq!(duplicates[0], json!({ "kind": "fresh" }));
    assert_eq!(duplicates[1]["kind"], "invalid");
    assert_eq!(duplicates[1]["error"]["code"], 1201);
    assert_eq!(
        duplicates[1]["error"]["data"],
        json!({ "kind": "unsupported_locator", "path": "inputs[1]" })
    );
    assert_eq!(duplicates[2]["kind"], "invalid");
    assert_eq!(duplicates[2]["error"]["data"]["kind"], "invalid_input");
}
